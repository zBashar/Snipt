// Settings live in one small ini file. The words are here too, in English and Arabic.
#include "snipt.h"
#include <shlobj.h>

Settings settings;
#ifdef SNIPT_TESTS
bool neverSave = false; // nor load: what a test sets stays set
#endif

static bool portable = false;

// A snipt.ini beside the exe makes Snipt portable. Otherwise it goes in the user's AppData folder.
static const wstring& IniPath()
{
    static wstring path;
    if (!path.empty()) return path;
    wchar_t exe[MAX_PATH];
    GetModuleFileNameW(nullptr, exe, MAX_PATH);
    wstring beside(exe);
    beside = beside.substr(0, beside.find_last_of(L'\\')) + L"\\snipt.ini";
#ifdef SNIPT_TESTS // never the user's own settings, and a file per run
    portable = true;
    return path = beside.substr(0, beside.find_last_of(L'.')) + L"-test-" + std::to_wstring(GetCurrentProcessId()) + L".ini";
#endif
    if (GetFileAttributesW(beside.c_str()) != INVALID_FILE_ATTRIBUTES)
    {
        portable = true;
        return path = beside;
    }
    PWSTR folder = nullptr;
    SHGetKnownFolderPath(FOLDERID_RoamingAppData, 0, nullptr, &folder);
    path = wstring(folder ? folder : L".") + L"\\Snipt";
    CoTaskMemFree(folder);
    CreateDirectoryW(path.c_str(), nullptr);
    return path += L"\\snipt.ini";
}

static int ReadInt(const wchar_t* key, int fallback)
{
    wchar_t text[32];
    GetPrivateProfileStringW(L"snipt", key, L"", text, 32, IniPath().c_str());
    return *text ? _wtoi(text) : fallback;
}

void Settings::Load()
{
#ifdef SNIPT_TESTS
    if (neverSave) return;
#endif
    arabic = ReadInt(L"arabic", PRIMARYLANGID(GetUserDefaultUILanguage()) == LANG_ARABIC) != 0;
    dark = ReadInt(L"dark", 0) != 0;
    replaceSnippingTool = ReadInt(L"replaceSnippingTool", 1) != 0;
    copyRightAway = ReadInt(L"copyAtOnce", 1) != 0;
    jpg = ReadInt(L"jpg", 0) != 0;
    captures = ReadInt(L"tips", 0);
    videoLines = ReadInt(L"videoLines", 0);
    videoPcSound = ReadInt(L"videoPcSound", 1) != 0;
    videoMic = ReadInt(L"videoMic", 0) != 0;
    startMenu = ReadInt(L"startMenu", 0) != 0;
    autoUpdate = ReadInt(L"autoUpdate", 1) != 0;
    testVersions = ReadInt(L"testVersions", 0) != 0;
    lastCheck = ReadInt(L"lastCheck", 0);
    historyFrom = ReadInt(L"historyFrom", 0);
    backdrop = std::clamp(ReadInt(L"backdrop", 1), 1, kBackdrops);
    backdropRoom = std::clamp(ReadInt(L"backdropRoom", 1), 0, 2);
    backdropShadow = ReadInt(L"backdropShadow", 1) != 0;
    backdropRound = ReadInt(L"backdropRound", 1) != 0;
    areaKey = (UINT)ReadInt(L"areaKey", (int)areaKey);
    widgetKey = (UINT)ReadInt(L"widgetKey", (int)widgetKey);
    againKey = (UINT)ReadInt(L"againKey", (int)againKey);
    wchar_t path[1024];
    GetPrivateProfileStringW(L"snipt", L"folder", L"", path, 1024, IniPath().c_str());
    folder = path;
    GetPrivateProfileStringW(L"snipt", L"exe", L"", path, 1024, IniPath().c_str());
    exe = path;
    if (folder.empty())
    {
        PWSTR pictures = nullptr;
        SHGetKnownFolderPath(FOLDERID_Pictures, 0, nullptr, &pictures);
        folder = wstring(pictures ? pictures : L"C:") + L"\\Snipt";
        CoTaskMemFree(pictures);
    }
}

void Settings::Save() const
{
#ifdef SNIPT_TESTS
    if (neverSave) return;
#endif
    const wstring& file = IniPath();
    // Windows writes the ini in the old 8-bit encoding unless it already starts with a Unicode mark.
    HANDLE created = CreateFileW(file.c_str(), GENERIC_WRITE, 0, nullptr, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (created != INVALID_HANDLE_VALUE)
    {
        const wchar_t start[] = L"\xFEFF[snipt]\r\n";
        DWORD written;
        if (GetFileSize(created, nullptr) == 0) WriteFile(created, start, sizeof start - sizeof(wchar_t), &written, nullptr);
        CloseHandle(created);
    }
    auto put = [&](const wchar_t* key, int value) { WritePrivateProfileStringW(L"snipt", key, std::to_wstring(value).c_str(), file.c_str()); };
    put(L"arabic", arabic);
    put(L"dark", dark);
    put(L"replaceSnippingTool", replaceSnippingTool);
    put(L"copyAtOnce", copyRightAway);
    put(L"jpg", jpg);
    put(L"tips", captures);
    put(L"videoLines", videoLines);
    put(L"videoPcSound", videoPcSound);
    put(L"videoMic", videoMic);
    put(L"startMenu", startMenu);
    put(L"autoUpdate", autoUpdate);
    put(L"testVersions", testVersions);
    put(L"lastCheck", lastCheck);
    put(L"historyFrom", historyFrom);
    put(L"backdrop", backdrop);
    put(L"backdropRoom", backdropRoom);
    put(L"backdropShadow", backdropShadow);
    put(L"backdropRound", backdropRound);
    put(L"areaKey", (int)areaKey);
    put(L"widgetKey", (int)widgetKey);
    put(L"againKey", (int)againKey);
    WritePrivateProfileStringW(L"snipt", L"folder", folder.c_str(), file.c_str());
    WritePrivateProfileStringW(L"snipt", L"exe", exe.c_str(), file.c_str());
}

wstring KeyName(UINT key)
{
    if (!key) return L(S::NotSet);
    UINT vk = LOWORD(key), mods = HIWORD(key);
    wstring name;
    if (mods & MOD_WIN) name += L"Win+";
    if (mods & MOD_CONTROL) name += L"Ctrl+";
    if (mods & MOD_ALT) name += L"Alt+";
    if (mods & MOD_SHIFT) name += L"Shift+";
    if (vk == VK_SNAPSHOT) return name + L"PrtSc";
    if (vk >= VK_F1 && vk <= VK_F24) return name + L"F" + std::to_wstring(vk - VK_F1 + 1);
    if ((vk >= 'A' && vk <= 'Z') || (vk >= '0' && vk <= '9')) return name + (wchar_t)vk;
    wchar_t text[64] = L"?";
    LONG scan = MapVirtualKeyW(vk, MAPVK_VK_TO_VSC) << 16;
    if ((vk >= VK_PRIOR && vk <= VK_DOWN) || vk == VK_INSERT || vk == VK_DELETE) scan |= 1 << 24;
    GetKeyNameTextW(scan, text, 64);
    return name + text;
}

static const wchar_t* const runKey = L"Software\\Microsoft\\Windows\\CurrentVersion\\Run";

static wstring RunCommandLine()
{
    wchar_t exe[MAX_PATH];
    GetModuleFileNameW(nullptr, exe, MAX_PATH);
    return L"\"" + wstring(exe) + L"\" tray";
}

bool StartsWithWindows()
{
    wchar_t value[MAX_PATH + 16] = L"";
    DWORD size = sizeof value;
    return RegGetValueW(HKEY_CURRENT_USER, runKey, L"Snipt", RRF_RT_REG_SZ, nullptr, value, &size) == ERROR_SUCCESS && RunCommandLine() == value;
}

void SetStartsWithWindows(bool on)
{
    if (!on) { RegDeleteKeyValueW(HKEY_CURRENT_USER, runKey, L"Snipt"); return; }
    wstring command = RunCommandLine();
    RegSetKeyValueW(HKEY_CURRENT_USER, runKey, L"Snipt", REG_SZ, command.c_str(), (DWORD)(command.size() + 1) * sizeof(wchar_t));
}

// ---------------------------------------------------------------- shortcuts, so Snipt opens like any other program

static wstring ExePath()
{
    wchar_t exe[MAX_PATH];
    GetModuleFileNameW(nullptr, exe, MAX_PATH);
    return exe;
}

static wstring LinkPath(Place place)
{
    PWSTR folder = nullptr;
    SHGetKnownFolderPath(place == Place::Desktop ? FOLDERID_Desktop : FOLDERID_Programs, 0, nullptr, &folder);
    wstring path = folder ? wstring(folder) + L"\\Snipt.lnk" : L"";
    CoTaskMemFree(folder);
    return path;
}

bool HasShortcut(Place place)
{
    return GetFileAttributesW(LinkPath(place).c_str()) != INVALID_FILE_ATTRIBUTES;
}

bool WriteShortcut(const wstring& link)
{
    ComPtr<IShellLinkW> shortcut;
    ComPtr<IPersistFile> file;
    if (FAILED(CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&shortcut)))) return false;
    wstring exe = ExePath();
    shortcut->SetPath(exe.c_str());
    shortcut->SetWorkingDirectory(exe.substr(0, exe.find_last_of(L'\\')).c_str());
    shortcut->SetDescription(L"Screenshots and screen video");
    return SUCCEEDED(shortcut.As(&file)) && SUCCEEDED(file->Save(link.c_str(), TRUE));
}

void SetShortcut(Place place, bool on)
{
    wstring link = LinkPath(place);
    if (on) WriteShortcut(link);
    else DeleteFileW(link.c_str());
}

void PrepareShortcuts()
{
    const wstring exe = ExePath();
    if (portable || (settings.startMenu && settings.exe == exe)) return;
    for (Place place : { Place::StartMenu, Place::Desktop })
        if (HasShortcut(place) || (place == Place::StartMenu && !settings.startMenu)) SetShortcut(place, true);
    settings.startMenu = true;
    settings.exe = exe;
    settings.Save();
}

// ---------------------------------------------------------------- words, in the order of enum S

static const wchar_t* const words[(int)S::Count][2] =
{
    { L"Area", L"منطقة" },
    { L"Full screen", L"الشاشة كاملة" },
    { L"Whole page", L"الصفحة كاملة" },
    { L"Copy text", L"نسخ نص" },
    { L"Pick colour", L"التقاط لون" },
    { L"Same area", L"نفس المنطقة" },
    { L"Drag over part of the screen, or click a window or a panel in it. Scroll for a bigger or smaller part.", L"اسحب فوق جزء من الشاشة، أو اضغط على نافذة أو لوحة داخلها. حرّك العجلة لجزء أكبر أو أصغر." },
    { L"Takes everything on this screen.", L"يلتقط كل ما على هذه الشاشة." },
    { L"Click a page that is longer than your screen. Snipt scrolls it for you and makes one tall picture.", L"اضغط على صفحة أطول من شاشتك، وسيمررها Snipt بنفسه ويجمعها في صورة واحدة طويلة." },
    { L"Drag over words to copy them as text, or over a QR code to copy what it says.", L"اسحب فوق كلمات لنسخها كنص، أو فوق رمز QR لنسخ محتواه." },
    { L"Click anywhere to copy the code of that colour.", L"اضغط على أي نقطة لنسخ رمز لونها." },
    { L"Takes the same spot as your last snip again.", L"يلتقط مكان آخر لقطة مرة أخرى." },
    { L"Drag over what to film, or click a window. Then press Record.", L"اسحب فوق ما تريد تصويره، أو اضغط على نافذة، ثم اضغط تسجيل." },
    { L"Point at a button to see what it does.", L"مرّر المؤشر فوق أي زر لتعرف ماذا يفعل." },
    { L"Delay", L"تأخير" },
    { L"None", L"بدون" },
    { L"Settings", L"الإعدادات" },
    { L"Replace Snipping Tool", L"بديل أداة القص" },
    { L"PrtSc, Win+Shift+S, Win+Shift+R", L"PrtSc، Win+Shift+S، Win+Shift+R" },
    { L"Capture shortcut", L"اختصار الالتقاط" },
    { L"Menu shortcut", L"اختصار هذه القائمة" },
    { L"After selecting", L"بعد التحديد" },
    { L"Show tools", L"أظهر الأدوات" },
    { L"Just copy", L"انسخ مباشرة" },
    { L"Picture format", L"صيغة الصورة" },
    { L"Save to", L"مكان الحفظ" },
    { L"Change", L"تغيير" },
    { L"Start with Windows", L"التشغيل مع ويندوز" },
    { L"Quit Snipt", L"إغلاق Snipt" },
    { L"Not set", L"غير محدد" },
    { L"Press keys", L"اضغط الأزرار" },
    { L"In use by another app", L"يستخدمه برنامج آخر" },
    { L"Select", L"تحديد" },
    { L"Arrow", L"سهم" },
    { L"Line", L"خط" },
    { L"Rectangle", L"مستطيل" },
    { L"Ellipse", L"دائرة" },
    { L"Pen", L"قلم" },
    { L"Highlighter", L"قلم تظليل" },
    { L"Text", L"نص" },
    { L"Number", L"رقم" },
    { L"Blur", L"إخفاء" },
    { L"Undo", L"تراجع" },
    { L"Redo", L"إعادة" },
    { L"Pin to screen", L"تثبيت على الشاشة" },
    { L"Save", L"حفظ" },
    { L"Copy", L"نسخ" },
    { L"Close", L"إغلاق" },
    { L"Copied", L"تم النسخ" },
    { L"Saved", L"تم الحفظ" },
    { L"Text copied", L"تم نسخ النص" },
    { L"No text found", L"لا يوجد نص" },
    { L"Select a sharper or larger area.", L"حدد منطقة أوضح أو أكبر." },
    { L"Colour copied", L"تم نسخ اللون" },
    { L"Couldn't save", L"تعذّر الحفظ" },
    { L"Choose another folder in settings.", L"اختر مجلدًا آخر من الإعدادات." },
    { L"Couldn't copy", L"تعذّر النسخ" },
    { L"Another app is using the clipboard. Try again.", L"برنامج آخر يستخدم الحافظة. حاول مرة أخرى." },
    { L"Show in folder", L"عرض في المجلد" },
    { L"Drag an area, or click what you point at", L"اسحب لتحديد منطقة، أو اضغط على ما تشير إليه" },
    { L"Scroll for a bigger or smaller part.", L"حرّك العجلة لجزء أكبر أو أصغر." },
    { L"C copies the colour", L"C لنسخ اللون" },
    { L"Click to copy a colour", L"اضغط لنسخ اللون" },
    { L"Drag over the text or QR code to copy", L"اسحب فوق النص أو رمز QR الذي تريد نسخه" },
    { L"Click the page you want in full", L"اضغط على الصفحة التي تريدها كاملة" },
    { L"Snipt scrolls it from top to bottom and makes one tall picture", L"سيمررها Snipt من أعلاها إلى أسفلها ويجمعها في صورة واحدة طويلة" },
    { L"Whole page copied", L"تم نسخ الصفحة كاملة" },
    { L"Part of the page copied", L"تم نسخ جزء من الصفحة" },
    { L"It stopped because the mouse moved.", L"توقف لأن الفأرة تحركت." },
    { L"It stopped because the page changed.", L"توقف لأن الصفحة تغيّرت." },
    { L"Making one tall picture", L"جارٍ تكوين صورة واحدة طويلة" },
    { L"Keep the mouse still. Esc stops.", L"لا تحرّك الفأرة. Esc للإيقاف." },
    { L"This doesn't scroll", L"هذا الجزء لا يتحرك" },
    { L"Pick a page or a list that goes on below what you can see.", L"اختر صفحة أو قائمة لها بقية أسفل ما تراه." },
    { L"Light or dark", L"فاتح أو داكن" },
    { L"Language", L"اللغة" },
    { L"Opacity", L"الشفافية" },
    { L"Can't read text yet", L"لا يمكن قراءة النص بعد" },
    { L"Add a language with text recognition in Windows settings.", L"أضف لغة تدعم التعرّف على النص من إعدادات ويندوز." },
    { L"Colour", L"اللون" },
    { L"Size", L"الحجم" },
    { L"Open Snipt", L"فتح Snipt" },
    { L"Record video", L"تسجيل فيديو" },
    { L"Stop recording", L"إيقاف التسجيل" },
    { L"Record", L"تسجيل" },
    { L"Stop", L"إيقاف" },
    { L"60 fps, up to # MB a minute", L"60 إطارًا في الثانية، حتى # ميغابايت في الدقيقة" },
    { L"Saving", L"جارٍ الحفظ" },
    { L"Drag over the part to record, or click a window", L"اسحب فوق الجزء الذي تريد تسجيله، أو اضغط على نافذة" },
    { L"Couldn't record", L"تعذّر التسجيل" },
    { L"Updating the graphics driver may fix this.", L"قد يحل المشكلة تحديث تعريف كرت الشاشة." },
    { L"Gives you time to open a menu", L"يمنحك وقتًا لفتح قائمة قبل الالتقاط" },
    { L"Press Ctrl for the tools.", L"اضغط Ctrl لإظهار الأدوات." },
    { L"Press Ctrl to just copy.", L"اضغط Ctrl للنسخ مباشرة." },
    { L"Tools", L"الأدوات" },
    { L"For saving, and pasting as a file", L"للحفظ وللصق كملف" },
    { L"Saved and copied", L"تم الحفظ والنسخ" },
    { L"Add shortcut to", L"إضافة اختصار إلى" },
    { L"Start menu", L"قائمة ابدأ" },
    { L"Desktop", L"سطح المكتب" },
    { L"Automatic updates", L"تحديث تلقائي" },
    { L"Test versions", L"الإصدارات التجريبية" },
    { L"Changes before everyone else gets them", L"تصلك التغييرات قبل الجميع" },
    { L"Check now", L"تحقق الآن" },
    { L"Restart", L"إعادة التشغيل" },
    { L"Version #", L"الإصدار #" },
    { L"Checking", L"جارٍ التحقق" },
    { L"Version # is the latest", L"الإصدار # هو الأحدث" },
    { L"Version # is ready", L"الإصدار # جاهز" },
    { L"Restart Snipt to use it, or wait for next time.", L"أعد تشغيل Snipt لاستخدامه." },
    { L"Couldn't reach GitHub", L"تعذّر الوصول إلى GitHub" },
    { L"The download looked wrong", L"الملف المنزّل غير سليم" },
    { L"This folder can't be changed", L"لا يمكن التعديل في هذا المجلد" },
    { L"Snipt is now version #", L"أصبح Snipt بالإصدار #" },
    { L"PC sound", L"صوت الجهاز" },
    { L"Microphone", L"الميكروفون" },
    { L"No microphone found", L"لا يوجد ميكروفون" },
    { L"Plug one in, or record without it.", L"وصّل ميكروفونًا، أو سجّل بدونه." },
    { L"Microphone is blocked", L"الميكروفون محظور" },
    { L"Let desktop apps use it in Windows privacy settings.", L"اسمح لبرامج سطح المكتب باستخدامه من إعدادات الخصوصية." },
    { L"No speakers found", L"لا توجد سماعات" },
    { L"Plug some in, or record without PC sound.", L"وصّل سماعات، أو سجّل بدون صوت الجهاز." },
    { L"Some sound is missing: a device was unavailable.", L"جزء من الصوت مفقود: أحد الأجهزة لم يكن متاحًا." },
    { L"Recent", L"الأخيرة" },
    { L"Kept on this PC for a week", L"تبقى على هذا الجهاز لمدة أسبوع" },
    { L"No snips yet", L"لا توجد لقطات بعد" },
    { L"Press # to take one.", L"اضغط # لالتقاط أول لقطة." },
    { L"Clear", L"مسح" },
    { L"Edit", L"تعديل" },
    { L"Drag it into any app", L"اسحبها إلى أي برنامج" },
    { L"Background", L"خلفية" },
    { L"Space around", L"المساحة حولها" },
    { L"Shadow", L"ظل" },
    { L"Round corners", L"زوايا دائرية" },
    { L"Hide e-mails and phone numbers", L"إخفاء الإيميلات وأرقام الهواتف" },
    { L"Looking", L"جارٍ البحث" },
    { L"Hidden: #", L"تم إخفاء: #" },
    { L"None found", L"لم يُعثر على شيء" },
    { L"QR code copied", L"تم نسخ رمز QR" },
    { L"Open link", L"فتح الرابط" },
    { L"Make a GIF", L"تحويل إلى GIF" },
    { L"Making a GIF", L"جارٍ إنشاء GIF" },
    { L"Click to stop", L"اضغط للإيقاف" },
    { L"Couldn't make the GIF", L"تعذّر إنشاء GIF" },
    { L"The recording can't be read.", L"لا يمكن قراءة التسجيل." },
    { L"Too long for a GIF", L"التسجيل طويل على GIF" },
    { L"It works for recordings of up to a minute.", L"يعمل مع التسجيلات حتى دقيقة واحدة." },
    { L"That file is gone", L"الملف لم يعد موجودًا" },
    { L"It was moved or deleted.", L"تم نقله أو حذفه." },
    { L"Play", L"تشغيل" },
    { L"Recent snips", L"آخر اللقطات" },
    { L"Your snips and recordings from the last week.", L"لقطاتك وتسجيلاتك من الأسبوع الأخير." },
    { L"Support Snipt", L"ادعم Snipt" },
    { L"It is free, and donations help", L"البرنامج مجاني، والتبرعات تساعد على استمراره" },
    { L"Donate", L"تبرّع" },
};

const wchar_t* L(S id)
{
    return words[(int)id][settings.arabic ? 1 : 0];
}

wstring Fill(S id, const wstring& value)
{
    wstring text = L(id);
    size_t at = text.find(L'#');
    return at == wstring::npos ? text : text.replace(at, 1, value);
}
