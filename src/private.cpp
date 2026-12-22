// Finds e-mail addresses and phone numbers in a line of text, so they can be covered before a picture is shared.
// When in doubt it says yes: covering too much is one click to undo, showing too much is not.
#include "snipt.h"

static bool Ascii(wchar_t c) { return (c >= L'a' && c <= L'z') || (c >= L'A' && c <= L'Z') || (c >= L'0' && c <= L'9'); }

// 0 to 9 in Western or either kind of Arabic digits, or -1
static int Digit(wchar_t c)
{
    if (c >= L'0' && c <= L'9') return c - L'0';
    if (c >= 0x0660 && c <= 0x0669) return c - 0x0660;
    if (c >= 0x06F0 && c <= 0x06F9) return c - 0x06F0;
    return -1;
}

static bool Dash(wchar_t c) { return c == L'-' || (c >= 0x2010 && c <= 0x2015) || c == 0x2212; }

struct Digits { size_t from, to; int value; }; // digits side by side

static bool LooksLikeDate(const Digits* r)
{
    auto length = [](const Digits& x) { return x.to - x.from; };
    auto year = [&](const Digits& x) { return (length(x) == 4 && x.value >= 1300 && x.value <= 2199) || length(x) == 2; }; // Hijri years as well
    auto part = [&](const Digits& x, int most) { return length(x) <= 2 && x.value >= 1 && x.value <= most; };
    return (length(r[0]) == 4 && year(r[0]) && part(r[1], 12) && part(r[2], 31))
        || (year(r[2]) && ((part(r[0], 31) && part(r[1], 12)) || (part(r[0], 12) && part(r[1], 31))));
}

static void FindEmails(const wstring& t, std::vector<Span>& found)
{
    auto name = [](wchar_t c) { return Ascii(c) || c == L'.' || c == L'_' || c == L'%' || c == L'+' || c == L'-' || c == L'\'' || c > 0x00BF; };
    for (size_t i = 0; i < t.size(); i++)
    {
        if (t[i] != L'@' && t[i] != 0x00A9 && t[i] != 0xFF20) continue; // small @ signs are sometimes read as ©
        size_t a = i, b = i + 1;
        if (a > 1 && t[a - 1] == L' ' && name(t[a - 2]) && t[i] == L'@' && b < t.size()) a--; // "someone @ example.com"
        const size_t left = a;
        while (a > 0 && name(t[a - 1])) a--;
        if (b + 1 < t.size() && t[b] == L' ' && t[i] == L'@' && a < left) b++;
        const size_t right = b;
        while (b < t.size() && name(t[b])) b++;
        if (a == left || b - right < 3) continue;
        const wstring domain = t.substr(right, b - right);
        const bool whole = domain.find(L'.', 1) != wstring::npos;
        if (!whole && (left != i || right != i + 1 || t[i] != L'@')) continue; // spaced out or misread, and no dot either
        found.push_back({ a, b });
    }
}

static void FindPhones(const wstring& t, std::vector<Span>& found)
{
    std::vector<Digits> runs;
    for (size_t i = 0; i < t.size();)
    {
        if (Digit(t[i]) < 0) { i++; continue; }
        Digits r = { i, i, 0 };
        for (; r.to < t.size() && Digit(t[r.to]) >= 0; r.to++) if (r.to - r.from < 9) r.value = r.value * 10 + Digit(t[r.to]);
        runs.push_back(r);
        i = r.to;
    }
    // What stands between two groups of digits: at most a few of these, and nothing else
    auto joined = [&](const Digits& a, const Digits& b)
    {
        if (b.from - a.to > 3) return false;
        for (size_t i = a.to; i < b.from; i++) if (t[i] != L' ' && t[i] != L'.' && t[i] != L'(' && t[i] != L')' && t[i] != L'/' && t[i] != 0x00A0 && !Dash(t[i])) return false;
        return true;
    };
    auto separator = [&](const Digits& a, const Digits& b, wchar_t c) { return b.from - a.to == 1 && (t[a.to] == c || (c == L'-' && Dash(t[a.to]))); };

    std::vector<bool> taken(runs.size()); // dates and network addresses are not phone numbers
    for (size_t i = 0; i + 2 < runs.size(); i++)
    {
        for (wchar_t c : { L'-', L'/', L'.' })
            if (separator(runs[i], runs[i + 1], c) && separator(runs[i + 1], runs[i + 2], c) && LooksLikeDate(&runs[i])
                && (i == 0 || !separator(runs[i - 1], runs[i], c)) && (i + 3 >= runs.size() || !separator(runs[i + 2], runs[i + 3], c)))
                taken[i] = taken[i + 1] = taken[i + 2] = true;
        if (i + 3 >= runs.size()) continue;
        bool address = i + 4 >= runs.size() || !separator(runs[i + 3], runs[i + 4], L'.');
        address &= i == 0 || !separator(runs[i - 1], runs[i], L'.');
        for (size_t k = i; k < i + 4; k++) address &= runs[k].to - runs[k].from <= 3 && runs[k].value < 256 && (k == i + 3 || separator(runs[k], runs[k + 1], L'.'));
        if (address) for (size_t k = i; k < i + 4; k++) taken[k] = true;
    }

    for (size_t i = 0; i < runs.size();)
    {
        if (taken[i]) { i++; continue; }
        size_t last = i;
        auto plus = [&](const Digits& r) { return (r.from > 0 && t[r.from - 1] == L'+') || (r.from > 1 && t[r.from - 1] == L'(' && t[r.from - 2] == L'+'); };
        while (last + 1 < runs.size() && !taken[last + 1] && joined(runs[last], runs[last + 1]) && !plus(runs[last + 1])) last++;
        int digits = 0;
        for (size_t k = i; k <= last; k++) digits += (int)(runs[k].to - runs[k].from);
        if (digits > 15) // two numbers next to each other: end the first one at the first space that can be its end
        {
            int sum = 0;
            for (size_t k = i; k < last; k++)
            {
                sum += (int)(runs[k].to - runs[k].from);
                if (sum < 8 || sum > 15 || t.substr(runs[k].to, runs[k + 1].from - runs[k].to).find(L' ') == wstring::npos) continue;
                last = k;
                digits = sum;
            }
        }
        const Digits &first = runs[i], &end = runs[last];
        const bool international = plus(first) || (first.to - first.from >= 10 && Digit(t[first.from]) == 0 && Digit(t[first.from + 1]) == 0);
        const bool alone = i == last;
        bool phone = digits >= 8 && digits <= 15;
        if (international) phone = digits >= 7 && digits <= 15;
        if (alone && !international && digits == 8) // may be a date without separators
        {
            const int year = first.value / 10000, month = first.value / 100 % 100, day = first.value % 100;
            if (year >= 1900 && year < 2100 && month >= 1 && month <= 12 && day >= 1 && day <= 31) phone = false;
        }
        if (!alone && !international)
        {
            // 555-0199, and otherwise not a list of small numbers: "12 40 7 183 20 61"
            if (digits == 7 && last == i + 1 && first.to - first.from == 3 && separator(first, end, L'-')) phone = true;
            int longest = 0;
            for (size_t k = i; k <= last; k++) longest = std::max(longest, (int)(runs[k].to - runs[k].from));
            const bool pairs = digits == 10 && last - i == 4 && Digit(t[first.from]) == 0; // 01 23 45 67 89
            if (longest < 3 && !pairs) phone = false;
            for (size_t k = i + 1; k <= last; k++) if (runs[k].to - runs[k].from == 1) phone = false;
        }
        // Part of something longer: a word, a price, a decimal, a web address
        size_t from = first.from, to = end.to;
        if (from > 0 && (Ascii(t[from - 1]) || t[from - 1] == L'_' || t[from - 1] == L'#' || t[from - 1] == L'$' || t[from - 1] == 0x20AC || t[from - 1] == 0x00A3)) phone = false;
        if (to < t.size() && (Ascii(t[to]) || t[to] == L'_' || t[to] == L'%')) phone = false;
        if (to + 1 < t.size() && (t[to] == L',' || t[to] == L':') && Digit(t[to + 1]) >= 0) phone = false;
        if (from > 1 && (t[from - 1] == L',' || t[from - 1] == L':') && Digit(t[from - 2]) >= 0) phone = false;
        if (phone)
        {
            while (from > 0 && (t[from - 1] == L'+' || t[from - 1] == L'(')) from--;
            found.push_back({ from, to });
        }
        i = last + 1;
    }
}

std::vector<Span> PrivateSpans(const wstring& text)
{
    std::vector<Span> found;
    FindEmails(text, found);
    std::vector<Span> phones;
    FindPhones(text, phones);
    for (const Span& p : phones)
        if (std::none_of(found.begin(), found.end(), [&](const Span& e) { return p.from < e.to && e.from < p.to; })) found.push_back(p);
    std::sort(found.begin(), found.end(), [](const Span& a, const Span& b) { return a.from < b.from; });
    return found;
}
