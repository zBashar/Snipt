// Reading text with the recogniser built into Windows. It runs on this PC; the picture is never sent anywhere, and nothing read is kept.
#include "snipt.h"
#undef GetCurrentTime
#include <thread>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Globalization.h>
#include <winrt/Windows.Graphics.Imaging.h>
#include <winrt/Windows.Media.Ocr.h>
#include <winrt/Windows.Storage.Streams.h>
#include <winrt/Windows.System.UserProfile.h>

using namespace winrt::Windows::Globalization;
using namespace winrt::Windows::Graphics::Imaging;
using namespace winrt::Windows::Media::Ocr;
using namespace winrt::Windows::Storage::Streams;

// Screen text is small. Doubling it makes the recogniser noticeably more accurate.
static ImageRef Double(const Image& in)
{
    auto out = std::make_shared<Image>(in.w * 2, in.h * 2);
    for (int y = 0; y < out->h; y++)
    {
        int y0 = std::max(0, (y - 1) / 2), y1 = std::min(in.h - 1, y0 + 1), fy = y ? (y & 1 ? 1 : 3) : 0;
        const Argb *a = in.Row(y0), *b = in.Row(y1);
        for (int x = 0; x < out->w; x++)
        {
            int x0 = std::max(0, (x - 1) / 2), x1 = std::min(in.w - 1, x0 + 1), fx = x ? (x & 1 ? 1 : 3) : 0;
            Argb result = 0xFF000000;
            for (int shift = 0; shift < 24; shift += 8)
            {
                auto part = [&](Argb p) { return (int)((p >> shift) & 255); };
                int top = part(a[x0]) * (4 - fx) + part(a[x1]) * fx, bottom = part(b[x0]) * (4 - fx) + part(b[x1]) * fx;
                result |= (Argb)((top * (4 - fy) + bottom * fy) / 16) << shift;
            }
            out->Row(y)[x] = result;
        }
    }
    return out;
}

// The recogniser lists words from left to right as they appear, which is backwards for Arabic. This puts them in the
// order they are read, keeping an English name or a "Windows 11" inside an Arabic sentence the right way round.
wstring ReadingOrder(std::vector<SeenWord> line)
{
    enum Kind { Neither, Left, Right };
    auto kind = [](const wstring& text)
    {
        if (ReadsRightToLeft(text)) return Right;
        for (wchar_t c : text) if (iswalpha(c)) return Left;
        return Neither;
    };
    std::stable_sort(line.begin(), line.end(), [](const SeenWord& a, const SeenWord& b) { return a.x < b.x; });
    int balance = 0;
    for (const SeenWord& w : line) balance += kind(w.text) == Right ? (int)w.text.size() : kind(w.text) == Left ? -(int)w.text.size() : 0;
    const bool arabic = balance > 0;

    // Group the words that run against the sentence, flip each group, then flip the whole line if it is Arabic.
    std::vector<std::vector<wstring>> groups;
    Kind previous = Neither;
    for (const SeenWord& w : line)
    {
        Kind k = kind(w.text);
        bool joins = !groups.empty() && (arabic ? previous == Left && k != Right : previous == Right && k == Right);
        if (joins) groups.back().push_back(w.text);
        else groups.push_back({ w.text });
        if (!joins || k != Neither) previous = k;
    }
    if (arabic) std::reverse(groups.begin(), groups.end());
    else for (auto& g : groups) std::reverse(g.begin(), g.end());

    wstring text;
    auto ideograph = [](wchar_t c) { return (c >= 0x3040 && c <= 0x30FF) || (c >= 0x3400 && c <= 0x9FFF); };
    for (const auto& g : groups)
        for (const wstring& word : g)
        {
            if (word.empty()) continue;
            if (!text.empty() && !(ideograph(text.back()) && ideograph(word[0]))) text += L' '; // Chinese and Japanese do not space words
            text += word;
        }
    return text;
}

static wstring Recognise(const SoftwareBitmap& bitmap, const OcrEngine& engine, int& score)
{
    wstring text;
    score = 0;
    for (const OcrLine& line : engine.RecognizeAsync(bitmap).get().Lines())
    {
        std::vector<SeenWord> words;
        for (const OcrWord& word : line.Words())
        {
            words.push_back({ word.BoundingRect().X, wstring(word.Text()) });
            int letters = 0;
            for (wchar_t c : words.back().text) letters += iswalnum(c) != 0;
            if (letters > 1) score += letters; // the wrong language tends to give scattered single letters
        }
        if (!text.empty()) text += L"\r\n";
        text += ReadingOrder(std::move(words));
    }
    return text;
}

// Hands the picture to each of the user's own languages in turn, so English and Arabic both work without a menu.
static int ForEachLanguage(ImageRef image, const std::function<void(const SoftwareBitmap&, const OcrEngine&, float zoom)>& read)
{
    const int limit = (int)OcrEngine::MaxImageDimension(), width = image->w;
    if (image->w * 2 <= limit && image->h * 2 <= limit && (long long)image->w * image->h < 4000000) image = Double(*image);
    const float zoom = (float)image->w / width;
    if (image->w > limit || image->h > limit) image = Crop(*image, Box(0, 0, std::min(image->w, limit), std::min(image->h, limit)));

    const uint8_t* bytes = (const uint8_t*)image->px.get();
    DataWriter writer;
    writer.WriteBytes(winrt::array_view<const uint8_t>(bytes, bytes + (size_t)image->w * image->h * 4));
    SoftwareBitmap bitmap = SoftwareBitmap::CreateCopyFromBuffer(writer.DetachBuffer(), BitmapPixelFormat::Bgra8, image->w, image->h, BitmapAlphaMode::Premultiplied);

    int tried = 0;
    auto attempt = [&](const Language& language)
    {
        OcrEngine engine = OcrEngine::TryCreateFromLanguage(language);
        if (!engine) return;
        read(bitmap, engine, zoom);
        tried++;
    };
    for (const winrt::hstring& tag : winrt::Windows::System::UserProfile::GlobalizationPreferences::Languages())
        if (tried < 4) attempt(Language(tag));
    if (!tried)
        for (const Language& language : OcrEngine::AvailableRecognizerLanguages())
            if (tried < 4) attempt(language);
    return tried;
}

static wstring ReadText(ImageRef image, bool& missing) // keeps the best reading
{
    wstring best;
    int bestScore = -1;
    missing = !ForEachLanguage(image, [&](const SoftwareBitmap& bitmap, const OcrEngine& engine, float)
    {
        int score;
        wstring text = Recognise(bitmap, engine, score);
        if (score > bestScore) { bestScore = score; best = text; }
    });
    return best;
}

void ReadTextAsync(ImageRef image)
{
    if (!image) return;
    std::thread([image]
    {
        auto text = new wstring();
        ::Read what = ::Read::Text;
        for (const wstring& code : ReadCodes(*image)) *text += (text->empty() ? L"" : L"\r\n") + code;
        if (!text->empty()) what = ::Read::Code;
        else
        {
            bool missing = false;
            try
            {
                winrt::init_apartment();
                *text = ReadText(image, missing);
            }
            catch (const winrt::hresult_error&) { missing = true; }
            winrt::uninit_apartment();
            if (missing) what = ::Read::NoLanguage;
        }
        PostMessageW(mainWindow, WM_TEXT_READY, (WPARAM)what, (LPARAM)text);
    }).detach();
}

// ---------------------------------------------------------------- what should not be shared

// Every language is asked and everything any of them finds counts, because missing one is worse than covering too much.
static void FindPrivate(ImageRef image, PrivateAreas& result)
{
    result.missing = !ForEachLanguage(image, [&](const SoftwareBitmap& bitmap, const OcrEngine& engine, float zoom)
    {
        for (const OcrLine& line : engine.RecognizeAsync(bitmap).get().Lines())
        {
            struct Seen { size_t from, to; winrt::Windows::Foundation::Rect r; };
            std::vector<Seen> words;
            wstring text;
            for (const OcrWord& word : line.Words())
            {
                const auto r = word.BoundingRect();
                // Columns of a table are not one number, so a wide gap counts as several spaces
                if (!words.empty()) text += r.X - (words.back().r.X + words.back().r.Width) > r.Height * 0.9f ? L"    " : L" ";
                words.push_back({ text.size(), text.size() + word.Text().size(), r });
                text += word.Text();
            }
            for (const Span& s : PrivateSpans(text))
            {
                float left = 1e9f, top = 1e9f, right = 0, bottom = 0;
                for (const Seen& w : words)
                {
                    if (w.to <= s.from || w.from >= s.to) continue;
                    left = std::min(left, w.r.X); top = std::min(top, w.r.Y);
                    right = std::max(right, w.r.X + w.r.Width); bottom = std::max(bottom, w.r.Y + w.r.Height);
                }
                if (right <= left) continue;
                const float slack = (bottom - top) * 0.25f; // letters like g and @ reach outside the box they are given
                RECT r = Clip({ (LONG)floorf((left - slack) / zoom), (LONG)floorf((top - slack) / zoom), (LONG)ceilf((right + slack) / zoom), (LONG)ceilf((bottom + slack) / zoom) }, Box(0, 0, image->w, image->h));
                auto same = std::find_if(result.areas.begin(), result.areas.end(), [&](const RECT& known) // found in another language already
                {
                    const RECT both = Clip(known, r);
                    return !Empty(both) && (int64_t)W(both) * H(both) * 2 > std::min((int64_t)W(known) * H(known), (int64_t)W(r) * H(r));
                });
                if (same == result.areas.end()) result.areas.push_back(r);
                else *same = Join(*same, r);
            }
        }
    });
}

void FindPrivateAsync(HWND who, ImageRef image, int ticket)
{
    if (!image) return;
    std::thread([=]
    {
        auto result = new PrivateAreas();
        result->ticket = ticket;
        try
        {
            winrt::init_apartment();
            FindPrivate(image, *result);
        }
        catch (const winrt::hresult_error&) { result->missing = true; }
        winrt::uninit_apartment();
        if (!PostMessageW(who, WM_PRIVATE, 0, (LPARAM)result)) delete result; // its window is gone
    }).detach();
}
