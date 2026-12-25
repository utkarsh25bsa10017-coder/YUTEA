/* YUTEA's Steam window fix: a stand-in for version.dll that sits next to
 * steamwebhelper.exe. Rockstar's SocialClubHelper.exe, which shows the
 * launcher's sign-in page, is the same kind of program and gets it too.
 *
 * Steam's window is drawn by steamwebhelper.exe (Chromium). Chromium draws
 * from a separate GPU process into a window that belongs to the main process.
 * Wine can only do that on X11; on the Mac the pixels are dropped and the
 * window stays black (it still takes clicks and typing). Chromium's
 * --in-process-gpu keeps the drawing in the main process. Steam's own
 * -cef-in-process-gpu option does not pass it on, so this DLL adds it to the
 * main process's command line before the program starts.
 *
 * --disable-stack-profiler is for a crash: on a random share of starts,
 * Chromium's profiler copies its own threads' stacks while they run. Under
 * Wine on the Mac it can read past the end of a stack and take the process
 * down, after which Steam may keep running without any window.
 *
 * Steam loads version.dll through libcef.dll. The file is not one of Steam's
 * own, so Steam's file check and updates leave it alone. Every version.dll
 * function is passed on to Wine's own version.dll.
 */
#include <windows.h>
#include <winternl.h>

static const WCHAR FLAGS[] = L" --in-process-gpu --disable-gpu --disable-gpu-compositing --disable-stack-profiler";

#define EXPORTS(X) \
    X(GetFileVersionInfoA) X(GetFileVersionInfoByHandle) X(GetFileVersionInfoExA) \
    X(GetFileVersionInfoExW) X(GetFileVersionInfoSizeA) X(GetFileVersionInfoSizeExA) \
    X(GetFileVersionInfoSizeExW) X(GetFileVersionInfoSizeW) X(GetFileVersionInfoW) \
    X(VerFindFileA) X(VerFindFileW) X(VerInstallFileA) X(VerInstallFileW) \
    X(VerLanguageNameA) X(VerLanguageNameW) X(VerQueryValueA) X(VerQueryValueW)

typedef UINT_PTR (WINAPI *fwd)(UINT_PTR, UINT_PTR, UINT_PTR, UINT_PTR,
                               UINT_PTR, UINT_PTR, UINT_PTR, UINT_PTR);

/* Wine's own version.dll, loaded on first use (not in DllMain). */
static FARPROC real(const char *name)
{
    static HMODULE mod;
    if (!mod) {
        WCHAR path[MAX_PATH];
        UINT n = GetSystemDirectoryW(path, MAX_PATH - 16);
        if (!n || n >= MAX_PATH - 16) return NULL;
        lstrcatW(path, L"\\version.dll");
        mod = LoadLibraryW(path);
    }
    return mod ? GetProcAddress(mod, name) : NULL;
}

/* No version.dll function has more than eight arguments, and on x64 the
 * caller cleans up, so passing eight along is safe for all of them. */
#define X(name) \
    UINT_PTR WINAPI yutea_##name(UINT_PTR a, UINT_PTR b, UINT_PTR c, UINT_PTR d, \
                                 UINT_PTR e, UINT_PTR f, UINT_PTR g, UINT_PTR h) \
    { \
        static fwd p; \
        if (!p) p = (fwd)(void *)real(#name); \
        return p ? p(a, b, c, d, e, f, g, h) : 0; \
    }
EXPORTS(X)
#undef X

static BOOL contains(const WCHAR *s, const WCHAR *what)
{
    int n = lstrlenW(what);
    for (; *s; s++) {
        int i = 0;
        while (i < n && s[i] == what[i]) i++;
        if (i == n) return TRUE;
    }
    return FALSE;
}

/* Wine's kernelbase copies the command line pointer when it starts, before
 * this DLL loads, and GetCommandLineW is just
 *     mov rax, [rip + offset] ; ret
 * so the copy it returns is found from that instruction. With any other code
 * nothing is touched (the process parameters are updated either way). */
static void update_cached(const WCHAR *before, WCHAR *after)
{
    HMODULE kb = GetModuleHandleW(L"kernelbase.dll");
    const BYTE *code = kb ? (const BYTE *)(void *)GetProcAddress(kb, "GetCommandLineW") : NULL;
    WCHAR **slot;

    if (!code || code[0] != 0x48 || code[1] != 0x8b || code[2] != 0x05 || code[7] != 0xc3) return;
    slot = (WCHAR **)(code + 7 + *(const int *)(code + 3));
    if (*slot == before) *slot = after;
}

static void add_flags(void)
{
    UNICODE_STRING *cmd = &NtCurrentTeb()->ProcessEnvironmentBlock->ProcessParameters->CommandLine;
    WCHAR exe[MAX_PATH], *buf;
    DWORD i, n = GetModuleFileNameW(NULL, exe, MAX_PATH);
    SIZE_T old, bytes, k;

    if (!n || n >= MAX_PATH || !cmd->Buffer) return;
    for (i = 0; i < n; i++) if (exe[i] >= 'A' && exe[i] <= 'Z') exe[i] += 'a' - 'A';
    if (!contains(exe, L"steamwebhelper.exe") && !contains(exe, L"socialclubhelper.exe")) return;
    /* Only the main process: Chromium's child processes have --type=... */
    if (contains(cmd->Buffer, L"--type=") || contains(cmd->Buffer, L"--in-process-gpu")) return;

    old = lstrlenW(cmd->Buffer) * sizeof(WCHAR);
    bytes = old + sizeof(FLAGS);
    if (bytes > 0xfffe) return;
    if (!(buf = HeapAlloc(GetProcessHeap(), 0, bytes))) return;
    for (k = 0; k < old / sizeof(WCHAR); k++) buf[k] = cmd->Buffer[k];
    for (k = 0; k < sizeof(FLAGS) / sizeof(WCHAR); k++) buf[old / sizeof(WCHAR) + k] = FLAGS[k];
    update_cached(cmd->Buffer, buf);
    cmd->Buffer = buf;
    cmd->Length = (USHORT)(bytes - sizeof(WCHAR));
    cmd->MaximumLength = (USHORT)bytes;
}

BOOL WINAPI DllMain(HINSTANCE inst, DWORD reason, LPVOID reserved)
{
    (void)reserved;
    if (reason == DLL_PROCESS_ATTACH) {
        DisableThreadLibraryCalls(inst);
        add_flags();
    }
    return TRUE;
}
