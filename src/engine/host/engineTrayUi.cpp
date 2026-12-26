#ifdef _WIN32
#include "engineTrayUi.hpp"

#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <winsock2.h>
#include <ws2tcpip.h>
#include <iphlpapi.h>
#include <windows.h>
#include <commctrl.h>
#include <dwmapi.h>
#include <shellapi.h>
#include <shlobj.h>

#include <algorithm>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

namespace ff {

namespace fs = std::filesystem;

namespace {

constexpr UINT WM_TRAY_ICON = WM_APP + 1;
constexpr UINT_PTR TIMER_POLL_CHILD = 101;
constexpr UINT ID_BTN_TOGGLE = 1001;
constexpr UINT ID_CMB_BIND = 1002;
constexpr UINT ID_EDT_EPORT = 1003;
constexpr UINT ID_EDT_CPORT = 1004;
constexpr UINT ID_EDT_WS = 1005;
constexpr UINT ID_BTN_BROWSE = 1006;
constexpr UINT ID_CHK_WSL = 1007;
constexpr UINT ID_CHK_AUTOSTART = 1008;
constexpr UINT ID_BTN_COPY_IP = 1009;
constexpr UINT ID_BTN_MIN_TRAY = 1010;
constexpr UINT ID_BTN_EXIT = 1011;
constexpr UINT ID_TRAY_OPEN = 2001;
constexpr UINT ID_TRAY_TOGGLE = 2002;
constexpr UINT ID_TRAY_COPY = 2003;
constexpr UINT ID_TRAY_EXIT = 2004;

struct ManagerConfig {
    bool bindLan = true;
    uint16_t enginePort = 12346;
    uint16_t computePort = 12345;
    bool enableWsl = true;
    bool startWithWindows = false;
    std::wstring workspaceRoot;
};

struct ManagerState {
    fs::path exePath;
    ManagerConfig cfg;
    std::wstring lanIp = L"127.0.0.1";
    HANDLE childProc = nullptr;
    DWORD childPid = 0;
    HWND hwnd = nullptr;
    HWND lblStatus = nullptr;
    HWND lblEndpoint = nullptr;
    HWND btnToggle = nullptr;
    HWND cmbBind = nullptr;
    HWND edtEPort = nullptr;
    HWND edtCPort = nullptr;
    HWND edtWs = nullptr;
    HWND chkWsl = nullptr;
    HWND chkAuto = nullptr;
    HFONT fontUi = nullptr;
    HFONT fontBold = nullptr;
    HFONT fontMono = nullptr;
    HBRUSH brBg = nullptr;
    HBRUSH brCard = nullptr;
    HBRUSH brEdit = nullptr;
    NOTIFYICONDATAW nid{};
    bool trayAdded = false;
    bool forceQuit = false;
};

fs::path configFilePath() {
    wchar_t buf[MAX_PATH] = {};
    const DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", buf, MAX_PATH);
    fs::path base = (n > 0 && n < MAX_PATH) ? fs::path(buf) : fs::temp_directory_path();
    std::error_code ec;
    fs::create_directories(base / L"freeFOAM", ec);
    return base / L"freeFOAM" / L"engineManager.ini";
}

std::wstring defaultWsPath() {
    wchar_t buf[MAX_PATH] = {};
    const DWORD n = GetEnvironmentVariableW(L"USERPROFILE", buf, MAX_PATH);
    if (n > 0 && n < MAX_PATH) {
        return (fs::path(buf) / L"freeFOAMCases").wstring();
    }
    return L"freeFOAMCases";
}

std::string wideToUtf8(const std::wstring& ws) {
    if (ws.empty()) return {};
    const int n = WideCharToMultiByte(CP_UTF8, 0, ws.c_str(), static_cast<int>(ws.size()), nullptr, 0, nullptr, nullptr);
    std::string out(static_cast<size_t>(std::max(0, n)), '\0');
    if (n > 0) WideCharToMultiByte(CP_UTF8, 0, ws.c_str(), static_cast<int>(ws.size()), out.data(), n, nullptr, nullptr);
    return out;
}

std::wstring utf8ToWide(const std::string& s) {
    if (s.empty()) return {};
    const int n = MultiByteToWideChar(CP_UTF8, 0, s.c_str(), static_cast<int>(s.size()), nullptr, 0);
    std::wstring out(static_cast<size_t>(std::max(0, n)), L'\0');
    if (n > 0) MultiByteToWideChar(CP_UTF8, 0, s.c_str(), static_cast<int>(s.size()), out.data(), n);
    return out;
}

std::wstring detectLanIpv4() {
    ULONG bufLen = 16384;
    std::vector<uint8_t> buf(bufLen);
    auto* addrs = reinterpret_cast<IP_ADAPTER_ADDRESSES*>(buf.data());
    if (GetAdaptersAddresses(AF_INET, GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER, nullptr, addrs, &bufLen) == ERROR_BUFFER_OVERFLOW) {
        buf.resize(bufLen);
        addrs = reinterpret_cast<IP_ADAPTER_ADDRESSES*>(buf.data());
    }
    if (GetAdaptersAddresses(AF_INET, GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER, nullptr, addrs, &bufLen) != NO_ERROR) {
        return L"127.0.0.1";
    }
    std::wstring fallback = L"127.0.0.1";
    for (auto* a = addrs; a != nullptr; a = a->Next) {
        if (a->OperStatus != IfOperStatusUp) continue;
        if (a->IfType == IF_TYPE_SOFTWARE_LOOPBACK) continue;
        std::wstring desc = a->Description ? a->Description : L"";
        const bool isVirtual = desc.find(L"WSL") != std::wstring::npos || desc.find(L"Hyper-V") != std::wstring::npos || desc.find(L"Virtual") != std::wstring::npos;
        for (auto* ua = a->FirstUnicastAddress; ua != nullptr; ua = ua->Next) {
            if (!ua->Address.lpSockaddr || ua->Address.lpSockaddr->sa_family != AF_INET) continue;
            auto* sin = reinterpret_cast<sockaddr_in*>(ua->Address.lpSockaddr);
            char ipBuf[64] = {};
            if (!inet_ntop(AF_INET, &sin->sin_addr, ipBuf, sizeof(ipBuf))) continue;
            std::string ip(ipBuf);
            if (ip.rfind("169.254.", 0) == 0 || ip == "127.0.0.1") continue;
            if (!isVirtual) return utf8ToWide(ip);
            if (fallback == L"127.0.0.1") fallback = utf8ToWide(ip);
        }
    }
    return fallback;
}

void loadConfig(ManagerConfig& cfg) {
    cfg.workspaceRoot = defaultWsPath();
    std::ifstream ifs(configFilePath());
    if (!ifs) return;
    std::string line;
    while (std::getline(ifs, line)) {
        const size_t eq = line.find('=');
        if (eq == std::string::npos) continue;
        const std::string k = line.substr(0, eq);
        const std::string v = line.substr(eq + 1);
        if (k == "bindLan") cfg.bindLan = (v == "1");
        else if (k == "enginePort") cfg.enginePort = static_cast<uint16_t>(std::clamp(std::atoi(v.c_str()), 1024, 65535));
        else if (k == "computePort") cfg.computePort = static_cast<uint16_t>(std::clamp(std::atoi(v.c_str()), 1024, 65535));
        else if (k == "enableWsl") cfg.enableWsl = (v == "1");
        else if (k == "startWithWindows") cfg.startWithWindows = (v == "1");
        else if (k == "workspaceRoot" && !v.empty()) cfg.workspaceRoot = utf8ToWide(v);
    }
}

void saveConfig(const ManagerConfig& cfg) {
    std::ofstream ofs(configFilePath(), std::ios::trunc);
    if (!ofs) return;
    ofs << "bindLan=" << (cfg.bindLan ? "1" : "0") << "\n"
        << "enginePort=" << cfg.enginePort << "\n"
        << "computePort=" << cfg.computePort << "\n"
        << "enableWsl=" << (cfg.enableWsl ? "1" : "0") << "\n"
        << "startWithWindows=" << (cfg.startWithWindows ? "1" : "0") << "\n"
        << "workspaceRoot=" << wideToUtf8(cfg.workspaceRoot) << "\n";
}

void syncAutostartRegistry(const fs::path& exePath, bool enable) {
    HKEY hKey = nullptr;
    if (RegOpenKeyExW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Run", 0, KEY_SET_VALUE, &hKey) != ERROR_SUCCESS) {
        return;
    }
    if (enable) {
        const std::wstring val = L"\"" + exePath.wstring() + L"\"";
        RegSetValueExW(hKey, L"freeFOAMEngine", 0, REG_SZ, reinterpret_cast<const BYTE*>(val.c_str()), static_cast<DWORD>((val.size() + 1) * sizeof(wchar_t)));
    } else {
        RegDeleteValueW(hKey, L"freeFOAMEngine");
    }
    RegCloseKey(hKey);
}

void copyTextToClipboard(HWND hwnd, const std::wstring& text) {
    if (!OpenClipboard(hwnd)) return;
    EmptyClipboard();
    const size_t bytes = (text.size() + 1) * sizeof(wchar_t);
    HGLOBAL mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
    if (mem) {
        void* dst = GlobalLock(mem);
        if (dst) {
            std::memcpy(dst, text.c_str(), bytes);
            GlobalUnlock(mem);
        }
        SetClipboardData(CF_UNICODETEXT, mem);
    }
    CloseClipboard();
}

bool isChildRunning(ManagerState& st) {
    if (!st.childProc) return false;
    DWORD code = 0;
    if (GetExitCodeProcess(st.childProc, &code) && code == STILL_ACTIVE) {
        return true;
    }
    CloseHandle(st.childProc);
    st.childProc = nullptr;
    st.childPid = 0;
    return false;
}

void stopEngineChild(ManagerState& st) {
    if (st.childProc) {
        TerminateProcess(st.childProc, 0);
        WaitForSingleObject(st.childProc, 2000);
        CloseHandle(st.childProc);
        st.childProc = nullptr;
        st.childPid = 0;
    }
}

void readUiIntoConfig(ManagerState& st) {
    st.cfg.bindLan = (SendMessageW(st.cmbBind, CB_GETCURSEL, 0, 0) == 0);
    wchar_t pbuf[32] = {};
    GetWindowTextW(st.edtEPort, pbuf, 31);
    const int ep = _wtoi(pbuf);
    if (ep >= 1024 && ep <= 65535) st.cfg.enginePort = static_cast<uint16_t>(ep);
    GetWindowTextW(st.edtCPort, pbuf, 31);
    const int cp = _wtoi(pbuf);
    if (cp >= 1024 && cp <= 65535) st.cfg.computePort = static_cast<uint16_t>(cp);
    wchar_t wbuf[MAX_PATH] = {};
    GetWindowTextW(st.edtWs, wbuf, MAX_PATH - 1);
    if (wbuf[0]) st.cfg.workspaceRoot = wbuf;
    st.cfg.enableWsl = (SendMessageW(st.chkWsl, BM_GETCHECK, 0, 0) == BST_CHECKED);
    st.cfg.startWithWindows = (SendMessageW(st.chkAuto, BM_GETCHECK, 0, 0) == BST_CHECKED);
}

bool startEngineChild(ManagerState& st) {
    if (isChildRunning(st)) return true;
    readUiIntoConfig(st);
    saveConfig(st.cfg);
    syncAutostartRegistry(st.exePath, st.cfg.startWithWindows);
    if (!st.cfg.workspaceRoot.empty()) {
        std::error_code ec;
        fs::create_directories(fs::path(st.cfg.workspaceRoot), ec);
        SetEnvironmentVariableW(L"FREEFOAM_WORKSPACE_ROOT", st.cfg.workspaceRoot.c_str());
    }
    const std::wstring host = st.cfg.bindLan ? L"0.0.0.0" : L"127.0.0.1";
    const uint16_t cport = st.cfg.enableWsl ? st.cfg.computePort : 0;
    std::wostringstream cmd;
    cmd << L"\"" << st.exePath.wstring() << L"\" --host " << host
        << L" --port " << st.cfg.enginePort
        << L" --compute-port " << cport
        << L" --parent-pid " << GetCurrentProcessId();
    std::wstring cmdStr = cmd.str();
    STARTUPINFOW si{};
    si.cb = sizeof(si);
    PROCESS_INFORMATION pi{};
    const BOOL ok = CreateProcessW(
        st.exePath.c_str(),
        cmdStr.data(),
        nullptr,
        nullptr,
        FALSE,
        CREATE_NO_WINDOW,
        nullptr,
        st.exePath.parent_path().c_str(),
        &si,
        &pi
    );
    if (!ok) return false;
    CloseHandle(pi.hThread);
    st.childProc = pi.hProcess;
    st.childPid = pi.dwProcessId;
    return true;
}

void refreshStatusUi(ManagerState& st) {
    const bool running = isChildRunning(st);
    const std::wstring hostDisp = st.cfg.bindLan ? st.lanIp : L"127.0.0.1";
    std::wostringstream status;
    status << (running ? L"RUNNING  |  PID " : L"STOPPED  |  Standby");
    if (running) status << st.childPid;
    SetWindowTextW(st.lblStatus, status.str().c_str());

    std::wostringstream ep;
    ep << L"Engine: " << hostDisp << L":" << st.cfg.enginePort
       << L"   |   WSL2 Compute: " << (st.cfg.enableWsl ? std::to_wstring(st.cfg.computePort) : L"OFF");
    SetWindowTextW(st.lblEndpoint, ep.str().c_str());
    SetWindowTextW(st.btnToggle, running ? L"Stop Engine" : L"Start Engine");

    const BOOL editEn = running ? FALSE : TRUE;
    EnableWindow(st.cmbBind, editEn);
    EnableWindow(st.edtEPort, editEn);
    EnableWindow(st.edtCPort, editEn);
    EnableWindow(st.edtWs, editEn);
    EnableWindow(st.chkWsl, editEn);

    if (st.trayAdded) {
        std::wstring tip = running ? (L"freeFOAM Engine (Running " + hostDisp + L":" + std::to_wstring(st.cfg.enginePort) + L")") : L"freeFOAM Engine (Stopped)";
        wcsncpy_s(st.nid.szTip, tip.c_str(), _TRUNCATE);
        Shell_NotifyIconW(NIM_MODIFY, &st.nid);
    }
    InvalidateRect(st.hwnd, nullptr, TRUE);
}

void showTrayMenu(ManagerState& st) {
    HMENU menu = CreatePopupMenu();
    if (!menu) return;
    const bool running = isChildRunning(st);
    AppendMenuW(menu, MF_STRING, ID_TRAY_OPEN, L"Open Engine Manager");
    AppendMenuW(menu, MF_STRING, ID_TRAY_TOGGLE, running ? L"Stop Engine" : L"Start Engine");
    AppendMenuW(menu, MF_STRING, ID_TRAY_COPY, (L"Copy LAN IP (" + st.lanIp + L")").c_str());
    AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
    AppendMenuW(menu, MF_STRING, ID_TRAY_EXIT, L"Exit freeFOAM Engine");
    POINT pt{};
    GetCursorPos(&pt);
    SetForegroundWindow(st.hwnd);
    TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, st.hwnd, nullptr);
    DestroyMenu(menu);
}

void browseWorkspace(ManagerState& st) {
    BROWSEINFOW bi{};
    bi.hwndOwner = st.hwnd;
    bi.lpszTitle = L"Select freeFOAM Server Workspace Root Folder";
    bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
    PIDLIST_ABSOLUTE pidl = SHBrowseForFolderW(&bi);
    if (!pidl) return;
    wchar_t pathBuf[MAX_PATH] = {};
    if (SHGetPathFromIDListW(pidl, pathBuf) && pathBuf[0]) {
        st.cfg.workspaceRoot = pathBuf;
        SetWindowTextW(st.edtWs, pathBuf);
        saveConfig(st.cfg);
    }
    CoTaskMemFree(pidl);
}

LRESULT CALLBACK managerWndProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    auto* st = reinterpret_cast<ManagerState*>(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
    switch (msg) {
        case WM_CREATE: {
            auto* cs = reinterpret_cast<CREATESTRUCTW*>(lp);
            st = reinterpret_cast<ManagerState*>(cs->lpCreateParams);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(st));
            st->hwnd = hwnd;

            const BOOL dark = TRUE;
            DwmSetWindowAttribute(hwnd, 20, &dark, sizeof(dark));

            st->fontUi = CreateFontW(-15, 0, 0, 0, FW_NORMAL, FALSE, FALSE, FALSE, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, L"Segoe UI");
            st->fontBold = CreateFontW(-16, 0, 0, 0, FW_SEMIBOLD, FALSE, FALSE, FALSE, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, L"Segoe UI");
            st->fontMono = CreateFontW(-14, 0, 0, 0, FW_NORMAL, FALSE, FALSE, FALSE, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, L"Consolas");
            st->brBg = CreateSolidBrush(RGB(19, 23, 30));
            st->brCard = CreateSolidBrush(RGB(27, 33, 43));
            st->brEdit = CreateSolidBrush(RGB(15, 19, 26));

            auto mkCtrl = [&](const wchar_t* cls, const wchar_t* text, DWORD style, int x, int y, int w, int h, UINT id, HFONT f) {
                HWND c = CreateWindowExW(0, cls, text, WS_CHILD | WS_VISIBLE | style, x, y, w, h, hwnd, reinterpret_cast<HMENU>(static_cast<UINT_PTR>(id)), nullptr, nullptr);
                SendMessageW(c, WM_SETFONT, reinterpret_cast<WPARAM>(f), TRUE);
                return c;
            };

            mkCtrl(L"STATIC", L"freeFOAM Engine Manager", 0, 20, 16, 260, 24, 0, st->fontBold);
            st->btnToggle = mkCtrl(L"BUTTON", L"Stop Engine", BS_PUSHBUTTON, 320, 14, 130, 30, ID_BTN_TOGGLE, st->fontBold);
            st->lblStatus = mkCtrl(L"STATIC", L"STOPPED", 0, 20, 44, 280, 20, 0, st->fontMono);
            st->lblEndpoint = mkCtrl(L"STATIC", L"", 0, 20, 68, 430, 20, 0, st->fontMono);

            mkCtrl(L"STATIC", L"Bind Mode", 0, 20, 108, 120, 22, 0, st->fontUi);
            st->cmbBind = mkCtrl(L"COMBOBOX", L"", CBS_DROPDOWNLIST | WS_VSCROLL, 150, 104, 185, 90, ID_CMB_BIND, st->fontUi);
            SendMessageW(st->cmbBind, CB_ADDSTRING, 0, reinterpret_cast<LPARAM>(L"LAN (0.0.0.0)"));
            SendMessageW(st->cmbBind, CB_ADDSTRING, 0, reinterpret_cast<LPARAM>(L"Local (127.0.0.1)"));
            SendMessageW(st->cmbBind, CB_SETCURSEL, st->cfg.bindLan ? 0 : 1, 0);
            mkCtrl(L"BUTTON", L"Copy IP", BS_PUSHBUTTON, 345, 104, 105, 26, ID_BTN_COPY_IP, st->fontUi);

            mkCtrl(L"STATIC", L"Engine / WSL Ports", 0, 20, 146, 125, 22, 0, st->fontUi);
            st->edtEPort = mkCtrl(L"EDIT", std::to_wstring(st->cfg.enginePort).c_str(), WS_BORDER | ES_NUMBER, 150, 142, 90, 24, ID_EDT_EPORT, st->fontMono);
            mkCtrl(L"STATIC", L"/", SS_CENTER, 245, 146, 16, 22, 0, st->fontUi);
            st->edtCPort = mkCtrl(L"EDIT", std::to_wstring(st->cfg.computePort).c_str(), WS_BORDER | ES_NUMBER, 266, 142, 90, 24, ID_EDT_CPORT, st->fontMono);

            mkCtrl(L"STATIC", L"Workspace Root", 0, 20, 184, 120, 22, 0, st->fontUi);
            st->edtWs = mkCtrl(L"EDIT", st->cfg.workspaceRoot.c_str(), WS_BORDER | ES_AUTOHSCROLL, 150, 180, 215, 24, ID_EDT_WS, st->fontMono);
            mkCtrl(L"BUTTON", L"Browse...", BS_PUSHBUTTON, 372, 179, 78, 26, ID_BTN_BROWSE, st->fontUi);

            st->chkWsl = mkCtrl(L"BUTTON", L"Enable WSL2 Compute Daemon (ConPTY + OpenFOAM)", BS_AUTOCHECKBOX, 20, 220, 420, 24, ID_CHK_WSL, st->fontUi);
            SendMessageW(st->chkWsl, BM_SETCHECK, st->cfg.enableWsl ? BST_CHECKED : BST_UNCHECKED, 0);

            st->chkAuto = mkCtrl(L"BUTTON", L"Start Engine Manager automatically with Windows", BS_AUTOCHECKBOX, 20, 248, 420, 24, ID_CHK_AUTOSTART, st->fontUi);
            SendMessageW(st->chkAuto, BM_SETCHECK, st->cfg.startWithWindows ? BST_CHECKED : BST_UNCHECKED, 0);

            mkCtrl(L"BUTTON", L"Hide to Tray", BS_PUSHBUTTON, 20, 290, 205, 32, ID_BTN_MIN_TRAY, st->fontUi);
            mkCtrl(L"BUTTON", L"Stop & Exit", BS_PUSHBUTTON, 245, 290, 205, 32, ID_BTN_EXIT, st->fontUi);

            st->nid.cbSize = sizeof(st->nid);
            st->nid.hWnd = hwnd;
            st->nid.uID = 1;
            st->nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            st->nid.uCallbackMessage = WM_TRAY_ICON;
            st->nid.hIcon = LoadIconW(nullptr, IDI_APPLICATION);
            wcsncpy_s(st->nid.szTip, L"freeFOAM Engine Manager", _TRUNCATE);
            st->trayAdded = Shell_NotifyIconW(NIM_ADD, &st->nid) != FALSE;

            startEngineChild(*st);
            refreshStatusUi(*st);
            SetTimer(hwnd, TIMER_POLL_CHILD, 750, nullptr);
            return 0;
        }
        case WM_CTLCOLORSTATIC:
        case WM_CTLCOLORBTN: {
            if (!st) break;
            auto hdc = reinterpret_cast<HDC>(wp);
            auto ctl = reinterpret_cast<HWND>(lp);
            SetBkMode(hdc, TRANSPARENT);
            if (ctl == st->lblStatus) {
                SetTextColor(hdc, isChildRunning(*st) ? RGB(52, 211, 153) : RGB(245, 158, 11));
            } else if (ctl == st->lblEndpoint) {
                SetTextColor(hdc, RGB(148, 163, 184));
            } else {
                SetTextColor(hdc, RGB(226, 232, 240));
            }
            return reinterpret_cast<LRESULT>(st->brBg);
        }
        case WM_CTLCOLOREDIT: {
            if (!st) break;
            auto hdc = reinterpret_cast<HDC>(wp);
            SetBkColor(hdc, RGB(15, 19, 26));
            SetTextColor(hdc, RGB(241, 245, 249));
            return reinterpret_cast<LRESULT>(st->brEdit);
        }
        case WM_ERASEBKGND: {
            if (!st) break;
            RECT rc{};
            GetClientRect(hwnd, &rc);
            FillRect(reinterpret_cast<HDC>(wp), &rc, st->brBg);
            return 1;
        }
        case WM_TIMER: {
            if (st && wp == TIMER_POLL_CHILD) {
                refreshStatusUi(*st);
            }
            return 0;
        }
        case WM_COMMAND: {
            if (!st) break;
            const UINT id = LOWORD(wp);
            if (id == ID_BTN_TOGGLE || id == ID_TRAY_TOGGLE) {
                if (isChildRunning(*st)) stopEngineChild(*st);
                else startEngineChild(*st);
                refreshStatusUi(*st);
            } else if (id == ID_BTN_COPY_IP || id == ID_TRAY_COPY) {
                copyTextToClipboard(hwnd, st->cfg.bindLan ? st->lanIp : L"127.0.0.1");
            } else if (id == ID_BTN_BROWSE) {
                browseWorkspace(*st);
            } else if (id == ID_CHK_AUTOSTART) {
                readUiIntoConfig(*st);
                saveConfig(st->cfg);
                syncAutostartRegistry(st->exePath, st->cfg.startWithWindows);
            } else if (id == ID_BTN_MIN_TRAY) {
                ShowWindow(hwnd, SW_HIDE);
            } else if (id == ID_TRAY_OPEN) {
                ShowWindow(hwnd, SW_SHOWNORMAL);
                SetForegroundWindow(hwnd);
            } else if (id == ID_BTN_EXIT || id == ID_TRAY_EXIT) {
                st->forceQuit = true;
                DestroyWindow(hwnd);
            }
            return 0;
        }
        case WM_TRAY_ICON: {
            if (!st) break;
            if (lp == WM_LBUTTONDBLCLK) {
                ShowWindow(hwnd, SW_SHOWNORMAL);
                SetForegroundWindow(hwnd);
            } else if (lp == WM_RBUTTONUP) {
                showTrayMenu(*st);
            }
            return 0;
        }
        case WM_CLOSE: {
            if (st && !st->forceQuit) {
                ShowWindow(hwnd, SW_HIDE);
                return 0;
            }
            DestroyWindow(hwnd);
            return 0;
        }
        case WM_DESTROY: {
            if (st) {
                KillTimer(hwnd, TIMER_POLL_CHILD);
                stopEngineChild(*st);
                if (st->trayAdded) Shell_NotifyIconW(NIM_DELETE, &st->nid);
                if (st->fontUi) DeleteObject(st->fontUi);
                if (st->fontBold) DeleteObject(st->fontBold);
                if (st->fontMono) DeleteObject(st->fontMono);
                if (st->brBg) DeleteObject(st->brBg);
                if (st->brCard) DeleteObject(st->brCard);
                if (st->brEdit) DeleteObject(st->brEdit);
            }
            PostQuitMessage(0);
            return 0;
        }
    }
    return DefWindowProcW(hwnd, msg, wp, lp);
}

}

int runEngineManagerTrayUi(const fs::path& exePath) {
    HANDLE singleMutex = CreateMutexW(nullptr, TRUE, L"Local\\freeFOAMEngineManagerSingleInstance");
    if (GetLastError() == ERROR_ALREADY_EXISTS) {
        if (HWND existing = FindWindowW(L"freeFOAMEngineManagerClass", nullptr)) {
            ShowWindow(existing, SW_SHOWNORMAL);
            SetForegroundWindow(existing);
        }
        if (singleMutex) CloseHandle(singleMutex);
        return 0;
    }

    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    INITCOMMONCONTROLSEX icc{sizeof(icc), ICC_STANDARD_CLASSES};
    InitCommonControlsEx(&icc);

    ManagerState st;
    st.exePath = exePath;
    loadConfig(st.cfg);
    st.lanIp = detectLanIpv4();

    WNDCLASSEXW wc{};
    wc.cbSize = sizeof(wc);
    wc.lpfnWndProc = managerWndProc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    wc.hIcon = LoadIconW(nullptr, IDI_APPLICATION);
    wc.lpszClassName = L"freeFOAMEngineManagerClass";
    RegisterClassExW(&wc);

    const DWORD style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    RECT rc{0, 0, 470, 342};
    AdjustWindowRect(&rc, style, FALSE);
    const int winW = rc.right - rc.left;
    const int winH = rc.bottom - rc.top;
    const int sx = (GetSystemMetrics(SM_CXSCREEN) - winW) / 2;
    const int sy = (GetSystemMetrics(SM_CYSCREEN) - winH) / 2;

    HWND hwnd = CreateWindowExW(
        0,
        wc.lpszClassName,
        L"freeFOAM Engine Manager",
        style,
        sx,
        sy,
        winW,
        winH,
        nullptr,
        nullptr,
        wc.hInstance,
        &st
    );
    if (!hwnd) {
        if (singleMutex) CloseHandle(singleMutex);
        CoUninitialize();
        return 1;
    }
    ShowWindow(hwnd, SW_SHOWNORMAL);
    UpdateWindow(hwnd);

    MSG msg{};
    while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if (singleMutex) CloseHandle(singleMutex);
    CoUninitialize();
    return 0;
}

}
#endif
