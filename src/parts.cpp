// Finding the panels, lists and toolbars inside a window.
#include "parts.h"
#include <uiautomation.h>

std::vector<Part> ChildWindows(HWND window)
{
    struct Seen { HWND hwnd; RECT r; };
    std::vector<Seen> seen;
    RECT whole;
    if (!GetWindowRect(window, &whole)) return {};
    seen.push_back({ window, whole });
    EnumChildWindows(window, [](HWND child, LPARAM out) -> BOOL // each one comes after the window it is in
    {
        auto& list = *(std::vector<Seen>*)out;
        if (!IsWindowVisible(child)) return TRUE;
        const HWND parent = GetAncestor(child, GA_PARENT);
        RECT r;
        GetWindowRect(child, &r);
        for (size_t i = list.size(); i-- > 0;)
            if (list[i].hwnd == parent) { r = Clip(r, list[i].r); break; }
        if (!Empty(r)) list.push_back({ child, r });
        return list.size() < 2000;
    }, (LPARAM)&seen);

    std::vector<Part> parts;
    for (size_t i = 1; i < seen.size(); i++) parts.push_back({ window, seen[i].r, true, false });
    return parts;
}

// ---------------------------------------------------------------- asking the program

struct PartFinder::State
{
    SRWLOCK lock = SRWLOCK_INIT;
    CONDITION_VARIABLE wake = CONDITION_VARIABLE_INIT;
    HWND tell = nullptr;
    bool quit = false, asked = false; // asked: there is a question nobody has started on
    HWND window = nullptr;
    RECT bounds = {};
    POINT p = {};
    std::vector<Part> found;
};

namespace
{
    struct Node
    {
        ComPtr<IUIAutomationElement> element;
        RECT r = {};
        bool panel = false, scrolls = false;
        ULONGLONG found = GetTickCount64(), opened = 0; // opened: when it was last asked what is inside
        std::vector<Node> inside;
    };

    struct Digger
    {
        PartFinder::State& state;
        ComPtr<IUIAutomation2> automation;
        ComPtr<IUIAutomationCacheRequest> request;
        ComPtr<IUIAutomationCondition> everything;
        std::vector<std::pair<HWND, std::unique_ptr<Node>>> windows;
        bool waking = false; // browsers know nothing about a page until they are asked, and then a little more each moment

        explicit Digger(PartFinder::State& s) : state(s)
        {
            if (FAILED(CoCreateInstance(__uuidof(CUIAutomation8), nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&automation)))) return;
            automation->put_AutoSetFocus(FALSE);
            automation->put_ConnectionTimeout(600);
            automation->put_TransactionTimeout(1000);
            automation->CreateTrueCondition(&everything);
            if (FAILED(automation->CreateCacheRequest(&request))) return;
            for (PROPERTYID id : { UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId, UIA_IsOffscreenPropertyId, UIA_ScrollVerticallyScrollablePropertyId })
                request->AddProperty(id);
            request->put_TreeFilter(everything.Get()); // the shortened view leaves out the page itself, which is what scrolls
        }

        bool Interrupted()
        {
            AcquireSRWLockShared(&state.lock);
            const bool yes = state.quit || state.asked;
            ReleaseSRWLockShared(&state.lock);
            return yes;
        }

        // Hands over what is known so far, so that a slow answer further in does not hold up the rest.
        void Tell(std::vector<Part>& found)
        {
            if (found.empty()) return;
            AcquireSRWLockExclusive(&state.lock);
            const bool tell = !state.quit && state.found.empty(); // otherwise it has yet to collect the last ones
            state.found.insert(state.found.end(), found.begin(), found.end());
            ReleaseSRWLockExclusive(&state.lock);
            found.clear();
            if (tell) PostMessageW(state.tell, WM_PARTS, 0, 0);
        }

        void Open(Node& node)
        {
            node.opened = GetTickCount64();
            node.inside.clear();
            ComPtr<IUIAutomationElementArray> children;
            int count = 0;
            if (FAILED(node.element->FindAllBuildCache(TreeScope_Children, everything.Get(), request.Get(), &children)) || !children) return;
            children->get_Length(&count);
            for (int i = 0; i < std::min(count, 3000); i++)
            {
                Node child;
                BOOL offscreen = FALSE;
                CONTROLTYPEID type = 0;
                if (FAILED(children->GetElement(i, &child.element))) continue;
                child.element->get_CachedIsOffscreen(&offscreen);
                if (offscreen) continue; // the pages behind the other tabs
                child.element->get_CachedBoundingRectangle(&child.r);
                child.element->get_CachedControlType(&type);
                VARIANT scrolls;
                VariantInit(&scrolls);
                child.element->GetCachedPropertyValue(UIA_ScrollVerticallyScrollablePropertyId, &scrolls);
                child.scrolls = scrolls.vt == VT_BOOL && scrolls.boolVal;
                VariantClear(&scrolls);
                for (CONTROLTYPEID kind : { UIA_PaneControlTypeId, UIA_ListControlTypeId, UIA_TreeControlTypeId, UIA_ToolBarControlTypeId, UIA_DocumentControlTypeId,
                    UIA_TableControlTypeId, UIA_DataGridControlTypeId, UIA_TabControlTypeId, UIA_WindowControlTypeId, UIA_MenuControlTypeId, UIA_EditControlTypeId,
                    UIA_CustomControlTypeId, UIA_AppBarControlTypeId })
                    child.panel |= type == kind;
                node.inside.push_back(std::move(child));
            }
        }

        static bool Big(const RECT& r) { return W(r) >= 200 && H(r) >= 150; }

        static bool Scrolls(const Node& node)
        {
            VARIANT scrolls;
            VariantInit(&scrolls);
            node.element->GetCurrentPropertyValue(UIA_ScrollVerticallyScrollablePropertyId, &scrolls);
            const bool yes = scrolls.vt == VT_BOOL && scrolls.boolVal;
            VariantClear(&scrolls);
            return yes;
        }

        // Only follows what is under the pointer, so even a huge page answers quickly.
        void Dig(Node& node, HWND window, RECT visible, POINT p, std::vector<Part>& out, int depth)
        {
            if (!node.opened) { Tell(out); Open(node); }
            for (Node& child : node.inside)
            {
                if (Interrupted()) return;
                const RECT r = Empty(child.r) ? visible : Clip(child.r, visible);
                if (!Has(r, p)) continue;
                if (waking && child.opened && Big(r)) // by now it may know more, about itself too
                {
                    if (child.inside.empty()) Open(child);
                    if (!child.scrolls) child.scrolls = Scrolls(child);
                }
                if (!Empty(child.r) && W(r) >= 24 && H(r) >= 16) out.push_back({ window, r, child.panel, child.scrolls });
                if (depth < 64 && W(r) >= 40 && H(r) >= 24) Dig(child, window, r, p, out, depth + 1);
            }
        }

        void Ask(HWND window, RECT bounds, POINT p)
        {
            std::vector<Part> out;
            waking = false;
            if (!request || !everything) return;
            if (Node& root = Root(window); root.element) Dig(root, window, bounds, p, out, 0);
            // Browsers, and the many apps built on one, keep the page in a window of its own and only tell those who ask that one.
            struct Search { POINT p; HWND page; } search = { p, nullptr };
            EnumChildWindows(window, [](HWND child, LPARAM to) -> BOOL
            {
                Search& s = *(Search*)to;
                RECT r;
                wchar_t kind[40] = L"";
                GetClassNameW(child, kind, 40);
                if (wcscmp(kind, L"Chrome_RenderWidgetHostHWND") || !IsWindowVisible(child) || !GetWindowRect(child, &r) || !Has(r, s.p)) return TRUE;
                s.page = child;
                return FALSE;
            }, (LPARAM)&search);
            RECT inside;
            if (search.page && GetWindowRect(search.page, &inside) && !Interrupted())
                if (Node& page = Root(search.page); page.element)
                {
                    waking = GetTickCount64() - page.found < 1500;
                    if (waking && page.inside.empty()) page.opened = 0;
                    out.push_back({ window, Clip(inside, bounds), true, Scrolls(page) });
                    Dig(page, window, Clip(inside, bounds), p, out, 0);
                }
            Tell(out);
        }

        Node& Root(HWND window)
        {
            for (auto& known : windows) if (known.first == window) return *known.second;
            auto fresh = std::make_unique<Node>();
            automation->ElementFromHandle(window, &fresh->element); // a program that is stuck, or runs as administrator, may not answer
            windows.emplace_back(window, std::move(fresh));
            return *windows.back().second;
        }
    };

    DWORD WINAPI Work(void* given)
    {
        std::unique_ptr<std::shared_ptr<PartFinder::State>> holder((std::shared_ptr<PartFinder::State>*)given);
        PartFinder::State& state = **holder;
        CoInitializeEx(nullptr, COINIT_MULTITHREADED);
        {
            Digger digger(state);
            int again = 0;
            AcquireSRWLockExclusive(&state.lock);
            while (!state.quit)
            {
                if (!state.asked)
                {
                    const bool timeout = !SleepConditionVariableSRW(&state.wake, &state.lock, again > 0 ? 200 : INFINITE, 0);
                    if (state.quit || (!state.asked && !timeout)) continue;
                    if (!state.asked) again--;
                }
                if (state.asked) again = 8;
                state.asked = false;
                const HWND window = state.window;
                const RECT bounds = state.bounds;
                const POINT p = state.p;
                ReleaseSRWLockExclusive(&state.lock);
                digger.Ask(window, bounds, p);
                AcquireSRWLockExclusive(&state.lock);
                if (!digger.waking) again = 0;
            }
            ReleaseSRWLockExclusive(&state.lock);
        }
        CoUninitialize();
        return 0;
    }
}

PartFinder::PartFinder(HWND tell) : state(std::make_shared<State>())
{
    state->tell = tell;
    auto* mine = new std::shared_ptr<State>(state);
    if (HANDLE thread = CreateThread(nullptr, 0, Work, mine, 0, nullptr)) CloseHandle(thread);
    else delete mine;
}

PartFinder::~PartFinder() // does not wait: the thread lets go of everything when the program it asked has answered
{
    AcquireSRWLockExclusive(&state->lock);
    state->quit = true;
    ReleaseSRWLockExclusive(&state->lock);
    WakeConditionVariable(&state->wake);
}

void PartFinder::Look(HWND window, RECT bounds, POINT p)
{
    AcquireSRWLockExclusive(&state->lock);
    state->window = window;
    state->bounds = bounds;
    state->p = p;
    state->asked = true;
    ReleaseSRWLockExclusive(&state->lock);
    WakeConditionVariable(&state->wake);
}

std::vector<Part> PartFinder::Collect()
{
    std::vector<Part> found;
    AcquireSRWLockExclusive(&state->lock);
    found.swap(state->found);
    ReleaseSRWLockExclusive(&state->lock);
    return found;
}
