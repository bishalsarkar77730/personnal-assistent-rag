"""
JARVIS System Controller
Opens apps, folders, URLs, and files on Windows via voice/text commands.
Handles English and Hinglish open-command patterns.
"""

import os
import re
import subprocess
import urllib.parse
import webbrowser
from pathlib import Path

# ── App / target registry ────────────────────────────────────────────────────
# kind: "shell" = subprocess, "url" = browser, "folder" = os.startfile
_APPS: dict[str, tuple[str, str]] = {
    # Browsers
    "chrome":               ("shell", "chrome"),
    "google chrome":        ("shell", "chrome"),
    "firefox":              ("shell", "firefox"),
    "edge":                 ("shell", "msedge"),
    "browser":              ("shell", "chrome"),

    # Communication
    "whatsapp":             ("shell", "start whatsapp:"),
    "telegram":             ("shell", "start tg:"),
    "discord":              ("shell", "discord"),

    # Streaming / Music
    "spotify":              ("shell", "start spotify:"),
    "youtube":              ("url",   "https://www.youtube.com"),
    "youtube music":        ("url",   "https://music.youtube.com"),
    "yt music":             ("url",   "https://music.youtube.com"),
    "youtube studio":       ("url",   "https://studio.youtube.com"),
    "netflix":              ("url",   "https://www.netflix.com"),
    "prime video":          ("url",   "https://www.primevideo.com"),

    # Google suite
    "gmail":                ("url",   "https://mail.google.com"),
    "google":               ("url",   "https://www.google.com"),
    "google docs":          ("url",   "https://docs.google.com"),
    "google drive":         ("url",   "https://drive.google.com"),
    "google meet":          ("url",   "https://meet.google.com"),
    "google calendar":      ("url",   "https://calendar.google.com"),

    # Windows system apps
    "notepad":              ("shell", "notepad"),
    "calculator":           ("shell", "calc"),
    "paint":                ("shell", "mspaint"),
    "file explorer":        ("shell", "explorer"),
    "explorer":             ("shell", "explorer"),
    "task manager":         ("shell", "taskmgr"),
    "settings":             ("shell", "start ms-settings:"),
    "control panel":        ("shell", "control"),
    "terminal":             ("shell", "wt"),
    "windows terminal":     ("shell", "wt"),
    "cmd":                  ("shell", "cmd"),
    "command prompt":       ("shell", "cmd"),
    "powershell":           ("shell", "powershell"),
    "snipping tool":        ("shell", "snippingtool"),
    "camera":               ("shell", "start microsoft.windows.camera:"),
    "clock":                ("shell", "start ms-clock:"),
    "photos":               ("shell", "start ms-photos:"),
    "store":                ("shell", "start ms-windows-store:"),
    "maps":                 ("shell", "start bingmaps:"),

    # Dev tools
    "vscode":               ("shell", "code"),
    "vs code":              ("shell", "code"),
    "visual studio code":   ("shell", "code"),
    "github":               ("url",   "https://github.com"),

    # Office (if installed)
    "word":                 ("shell", "winword"),
    "excel":                ("shell", "excel"),
    "powerpoint":           ("shell", "powerpnt"),
    "outlook":              ("shell", "outlook"),

    # Common folders
    "downloads":            ("folder", str(Path.home() / "Downloads")),
    "documents":            ("folder", str(Path.home() / "Documents")),
    "desktop":              ("folder", str(Path.home() / "Desktop")),
    "pictures":             ("folder", str(Path.home() / "Pictures")),
    "music folder":         ("folder", str(Path.home() / "Music")),
    "videos":               ("folder", str(Path.home() / "Videos")),
}

# ── Regex patterns — English + Hinglish ──────────────────────────────────────
_VERB_BEFORE = re.compile(
    r'\b(?:open|launch|start|run|show|'
    r'kholo?|chalao?|chala|kholna)\s+(.+?)\.?\s*$',
    re.IGNORECASE,
)
_VERB_AFTER = re.compile(
    r'\b(.+?)\s+(?:kholo?|chalao?|chala\s+(?:do|dena)|'
    r'open\s+karo?|start\s+karo?)\b'
    r'|(.+?)\s+(?:खोलो|खोल\s+दो|ओपन\s+करो)',
    re.IGNORECASE,
)

# ── Close-app patterns (checked BEFORE open) ─────────────────────────────────
_CLOSE_CMD = re.compile(
    r'\b(?:close|kill|quit|exit)\s+(.+?)\.?\s*$'
    r'|\b(.+?)\s+(?:band\s+(?:karo?|kar\s+do)|close\s+karo?)\b'
    r'|(.+?)\s+(?:बंद\s+(?:करो?|कर\s+दो))',
    re.IGNORECASE,
)

# Map app keys → process names for taskkill
_PROC_NAMES = {
    "chrome": "chrome.exe", "google chrome": "chrome.exe",
    "firefox": "firefox.exe", "edge": "msedge.exe", "browser": "chrome.exe",
    "whatsapp": "WhatsApp.exe", "telegram": "Telegram.exe",
    "discord": "Discord.exe", "spotify": "Spotify.exe",
    "notepad": "notepad.exe", "calculator": "CalculatorApp.exe",
    "paint": "mspaint.exe", "explorer": "explorer.exe",
    "vscode": "Code.exe", "vs code": "Code.exe", "visual studio code": "Code.exe",
    "word": "WINWORD.EXE", "excel": "EXCEL.EXE",
    "powerpoint": "POWERPNT.EXE", "outlook": "OUTLOOK.EXE",
    "terminal": "WindowsTerminal.exe", "cmd": "cmd.exe",
    "task manager": "Taskmgr.exe",
}

# ── Memory / learning patterns ───────────────────────────────────────────────
_REMEMBER_CMD = re.compile(
    r'\b(?:remember\s+(?:that\s+)?|note\s+(?:karo?|down)\s+(?:ki\s+)?|'
    r'yaad\s+rakh(?:o|na|le|lo)\s+(?:ki\s+)?)(.+)'
    r'|(?:याद\s+रख(?:ो|ना|\s+लो)\s+(?:कि\s+)?|नोट\s+करो?\s+(?:कि\s+)?)(.+)',
    re.IGNORECASE,
)
_RECALL_CMD = re.compile(
    r'\b(?:what\s+do\s+you\s+remember|kya\s+yaad\s+hai|show\s+(?:your\s+)?memor(?:y|ies))\b'
    r'|(?:क्या\s+याद\s+है|तुम्हें\s+क्या\s+याद)',
    re.IGNORECASE,
)

# ── Volume / system control patterns ─────────────────────────────────────────
_VOL_UP_CMD = re.compile(
    r'\b(?:volume\s+(?:up|badhao?|increase)|awaaz\s+badhao?|sound\s+(?:up|badhao?))\b'
    r'|(?:आवाज़?\s+बढ़ाओ?|वॉल्यूम\s+(?:बढ़ाओ?|अप))',
    re.IGNORECASE,
)
_VOL_DOWN_CMD = re.compile(
    r'\b(?:volume\s+(?:down|kam|ghatao?|decrease)|awaaz\s+kam|sound\s+(?:down|kam))\b'
    r'|(?:आवाज़?\s+कम|वॉल्यूम\s+(?:कम|डाउन))',
    re.IGNORECASE,
)
_MUTE_CMD = re.compile(
    r'\b(?:mute|silent\s+karo?|awaaz\s+band)\b|(?:म्यूट|आवाज़?\s+बंद)',
    re.IGNORECASE,
)
_SCREENSHOT_CMD = re.compile(
    r'\b(?:screenshot|screen\s*shot|ss\s+lo)\b|(?:स्क्रीनशॉट)',
    re.IGNORECASE,
)
_LOCK_CMD = re.compile(
    r'\b(?:lock\s+(?:the\s+)?(?:pc|computer|screen|system)|pc\s+lock)\b'
    r'|(?:कंप्यूटर\s+लॉक|स्क्रीन\s+लॉक|लॉक\s+करो?)',
    re.IGNORECASE,
)

# ── Timer / reminder patterns ────────────────────────────────────────────────
_TIMER_CMD = re.compile(
    r'(?:(\d+)\s*(?:minute|min|मिनट)|(\d+)\s*(?:second|sec|सेकंड))'
    r'.{0,20}?(?:timer|reminder|yaad\s+dila|alarm|टाइमर|रिमाइंडर|याद\s+दिला)'
    r'|(?:timer|alarm|टाइमर)\s*.{0,10}?(?:(\d+)\s*(?:minute|min|मिनट)|(\d+)\s*(?:second|sec|सेकंड))',
    re.IGNORECASE,
)

# ── Browser / media command patterns (Latin + Devanagari) ────────────────────

# Generic filler words — if entire query is one of these, open YT Music home
_GENERIC_WORDS = {
    'कोई', 'कुछ', 'कोई भी', 'कुछ भी', 'कोई सा', 'कोई गाना', 'कुछ गाना',
    'गाना', 'गाने', 'संगीत', 'music', 'song', 'songs', 'playlist',
    'any', 'anything', 'something', 'kuch', 'koi',
}

# Latin/Hinglish verb-first: "play X", "bajao X", "sunao X"
# NOTE: baja\s+do must come BEFORE bajao? so "baja do X" isn't mistakenly matched
_PLAY_VERB_FIRST_LAT = re.compile(
    r'\b(?:play|baja\s+do|bajao?|sunao?|sun\s+do|gaana?\s+chala)\s+(.{2,})',
    re.IGNORECASE,
)
# Devanagari verb-first: "प्ले X", "बजाओ X", "सुनाओ X"
_PLAY_VERB_FIRST_DEV = re.compile(
    r'(?:प्ले|बजाओ|सुनाओ|गाना\s+चला(?:ओ|ना)?)\s+(.{2,})',
)
# Devanagari verb-last: "X बजा दो", "X प्ले करो", "X सुना दो", "X चला दो"
_PLAY_VERB_LAST_DEV = re.compile(
    r'(.{2,}?)\s+(?:बजा\s*(?:दो|दे|दें|देना|दीजिए)'
    r'|प्ले\s*(?:करो?|कर\s*(?:दो|दे|दीजिए))'
    r'|सुना\s*(?:दो|दे|दें|देना)'
    r'|चला\s*(?:दो|दे|दीजिए))',
)
# Generic play intent (no specific query): "कोई गाना बजा दो", "music chala", "kuch bajao"
_PLAY_GENERIC = re.compile(
    r'(?:'
    # Devanagari generic
    r'(?:कोई|कुछ)\s*(?:भी\s*)?(?:गाना|गाने|संगीत|music|song)'
    r'|कुछ\s+(?:बजाओ|सुनाओ|चलाओ)'
    r'|(?:कोई|कुछ)\s+(?:भी\s+)?(?:बजाओ|सुनाओ|चलाओ)'
    # Latin/Hinglish generic
    r'|(?:koi|kuch)\s+(?:bhi\s+)?(?:gaana?|music|song|playlist)'
    r'|(?:koi|kuch)\s+(?:bhi\s+)?(?:bajao?|sunao?|chala)'
    r'|(?:gaana?|music|song)\s+(?:baja|chala|play)'
    r'|(?:baja|chala|play)\s*(?:do|dena|dete)\s*$'
    r')',
    re.IGNORECASE,
)

_SEARCH_CMD = re.compile(
    r'(?:'
    r'\b(?:search(?:\s+karo?)?|dhundo?|google\s+karo?|look\s+up)\s+(?:for\s+)?(.{2,})'  # Latin
    r'|(?:सर्च\s*(?:करो?)?|ढूंढो?|खोजो)\s+(.{2,})'  # Devanagari
    r')',
    re.IGNORECASE,
)
_PAUSE_CMD = re.compile(
    r'\b(?:pause|rok\s+do|music\s+(?:band|rok|stop)|ruk\s+ja)\b'
    r'|(?:रोको|रुको|पॉज|म्यूजिक\s+(?:बंद|रोको|रुको))',
    re.IGNORECASE,
)
_RESUME_CMD = re.compile(
    r'\b(?:resume|fir\s+se\s+(?:chala|play)|music\s+chala|unpause)\b'
    r'|(?:फिर\s+से\s+(?:चलाओ|बजाओ)|चालू\s+करो|रिज्यूम)',
    re.IGNORECASE,
)
_NEXT_CMD = re.compile(
    r'\b(?:next(?:\s+(?:song|track|gaana?))?|skip|agla\s+gaana?)\b'
    r'|(?:अगला\s+(?:गाना|गीत|ट्रैक)?|स्किप)',
    re.IGNORECASE,
)
_PREV_CMD = re.compile(
    r'\b(?:previous(?:\s+(?:song|track|gaana?))?|prev|pehla\s+gaana?)\b'
    r'|(?:पिछला\s+(?:गाना|गीत)?|पहला\s+गाना)',
    re.IGNORECASE,
)
_OPEN_BROWSER_CMD = re.compile(
    r'\b(?:open|kholo?|launch)\s+(?:(?:the\s+)?(?:internal\s+)?browser|neural\s+browser)\b'
    r'|(?:ब्राउज़र\s+खोलो?)',
    re.IGNORECASE,
)


def _extract_play_query(text: str):
    """
    Returns (query_str, is_generic) if any play intent detected, else None.
    is_generic=True → no specific song/artist named → open YT Music home.
    """
    # Generic check FIRST — prevents verb suffixes like "do"/"de" being captured as query
    if _PLAY_GENERIC.search(text):
        return ("", True)

    query = None

    # Latin verb-first ("play X", "baja do X", "bajao X")
    m = _PLAY_VERB_FIRST_LAT.search(text)
    if m:
        query = m.group(1).strip(" .?!,")

    # Devanagari verb-first ("प्ले X", "बजाओ X")
    if not query:
        m = _PLAY_VERB_FIRST_DEV.search(text)
        if m:
            query = m.group(1).strip(" .?!,")

    # Devanagari verb-last ("X बजा दो", "X प्ले करो")
    if not query:
        m = _PLAY_VERB_LAST_DEV.search(text)
        if m:
            query = m.group(1).strip(" .?!,")

    if query is None:
        return None

    # Strip trailing filler words from extracted query
    query = re.sub(
        r'\s+(?:ke\s+gaane?|ki\s+playlist|songs?|gaane?|गाने?|गाना|की\s+प्लेलिस्ट)\s*$',
        '', query, flags=re.IGNORECASE,
    ).strip()

    # Verb suffixes that got accidentally captured → treat as generic
    _VERB_JUNK = {'do', 'de', 'kar', 'karo', 'dena', 'na', 'to', 'dete', 'deti'}
    is_generic = (not query) or (query.lower() in _GENERIC_WORDS) or (query.lower() in _VERB_JUNK)
    return (query, is_generic)


class SystemController:
    """Intercepts open/close/volume/screenshot/lock commands and executes them."""

    def handle_command(self, text: str) -> str | None:
        """
        Returns a Hinglish response if a system command was found+executed,
        or None if the message is not a system command (let the AI handle it).
        Order matters: close → volume → screenshot → lock → open.
        """
        # Close app (must run before open — "band karo" vs "kholo")
        m = _CLOSE_CMD.search(text)
        if m:
            target = next((g for g in m.groups() if g), "").strip(" .?!,")
            if target:
                return self._close_app(target.lower())

        if _VOL_UP_CMD.search(text):
            return self._volume("up")
        if _VOL_DOWN_CMD.search(text):
            return self._volume("down")
        if _MUTE_CMD.search(text):
            return self._volume("mute")

        if _SCREENSHOT_CMD.search(text):
            return self._screenshot()

        if _LOCK_CMD.search(text):
            return self._lock()

        target = self._extract_target(text)
        if not target:
            return None
        return self._resolve(target.strip().lower())

    # ── Memory / learning (handled by app with RAG engine) ───────────────────

    def handle_memory_command(self, text: str):
        """
        Returns ("remember", fact) or ("recall", "") if a memory command
        is detected, else None. The app executes it against the RAG engine.
        """
        m = _REMEMBER_CMD.search(text)
        if m:
            fact = next((g for g in m.groups() if g), "").strip(" .?!,")
            if len(fact) >= 3:
                return ("remember", fact)
        if _RECALL_CMD.search(text):
            return ("recall", "")
        return None

    # ── Timer (scheduled by app with QTimer) ──────────────────────────────────

    def handle_timer_command(self, text: str):
        """Returns seconds (int) if a timer/reminder command is found, else None."""
        m = _TIMER_CMD.search(text)
        if not m:
            return None
        mins  = m.group(1) or m.group(3)
        secs  = m.group(2) or m.group(4)
        if mins:
            return int(mins) * 60
        if secs:
            return int(secs)
        return None

    # ── Close / volume / screenshot / lock implementations ───────────────────

    def _close_app(self, target: str) -> str:
        # Resolve target → process name
        proc = _PROC_NAMES.get(target)
        if not proc:
            key = max((k for k in _PROC_NAMES if k in target or target in k),
                      key=len, default=None)
            proc = _PROC_NAMES.get(key) if key else None
        if not proc:
            proc = target.replace(" ", "") + ".exe"
        try:
            r = subprocess.run(
                ["taskkill", "/IM", proc, "/F"],
                capture_output=True, timeout=10,
            )
            if r.returncode == 0:
                return f"Sir, {target} band kar diya."
            return f"Sir, {target} chal hi nahi raha tha."
        except Exception as e:
            return f"Sir, {target} band nahi hua: {e}"

    def _volume(self, action: str) -> str:
        import ctypes
        VK = {"mute": 0xAD, "down": 0xAE, "up": 0xAF}[action]
        presses = 1 if action == "mute" else 5   # 5 presses ≈ 10% change
        try:
            for _ in range(presses):
                ctypes.windll.user32.keybd_event(VK, 0, 0, 0)
                ctypes.windll.user32.keybd_event(VK, 0, 2, 0)
            return {"up":   "Sir, volume badha diya.",
                    "down": "Sir, volume kam kar diya.",
                    "mute": "Sir, mute kar diya."}[action]
        except Exception as e:
            return f"Sir, volume change nahi hua: {e}"

    def _screenshot(self) -> str:
        from datetime import datetime as _dt
        out_dir = Path.home() / "Pictures" / "JARVIS_Screenshots"
        out_dir.mkdir(parents=True, exist_ok=True)
        out = out_dir / f"jarvis_ss_{_dt.now().strftime('%Y%m%d_%H%M%S')}.png"
        try:
            from PIL import ImageGrab
            ImageGrab.grab().save(str(out))
            return f"Sir, screenshot le liya — {out.name} Pictures mein save hai."
        except ImportError:
            pass
        except Exception as e:
            return f"Sir, screenshot fail ho gaya: {e}"
        # Fallback: PowerShell screen capture
        try:
            ps = (
                "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; "
                "$b = New-Object Drawing.Bitmap([Windows.Forms.Screen]::PrimaryScreen.Bounds.Width, "
                "[Windows.Forms.Screen]::PrimaryScreen.Bounds.Height); "
                "[Drawing.Graphics]::FromImage($b).CopyFromScreen(0,0,0,0,$b.Size); "
                f"$b.Save('{out}')"
            )
            subprocess.run(["powershell", "-NoProfile", "-Command", ps],
                           capture_output=True, timeout=15)
            return f"Sir, screenshot le liya — {out.name} Pictures mein save hai."
        except Exception as e:
            return f"Sir, screenshot fail ho gaya: {e}"

    def _lock(self) -> str:
        try:
            subprocess.run(
                ["rundll32.exe", "user32.dll,LockWorkStation"], timeout=5
            )
            return "Sir, system lock kar raha hoon. Milte hain!"
        except Exception as e:
            return f"Sir, lock nahi hua: {e}"

    def handle_browser_command(self, text: str):
        """
        Returns (response_text, action_dict) for browser/media commands, else None.
        action_dict: {"type": "navigate", "url": "..."}
                  or {"type": "media", "action": "play_pause" | "next" | "prev"}
        """
        # ── Play a song / artist / generic → YouTube Music ───────────────
        play = _extract_play_query(text)
        if play is not None:
            query, is_generic = play
            if is_generic or not query:
                return ("Sir, YouTube Music khol raha hoon, gaana enjoy karein!",
                        {"type": "navigate", "url": "https://music.youtube.com", "autoplay": False})
            url = "https://music.youtube.com/search?q=" + urllib.parse.quote(query)
            return (f"Sir, '{query}' play kar raha hoon...",
                    {"type": "navigate", "url": url, "autoplay": True, "query": query})

        # ── Web search → Google ───────────────────────────────────────────
        m = _SEARCH_CMD.search(text)
        if m:
            query = (m.group(1) or m.group(2) or "").strip(" .?!")
            url = "https://www.google.com/search?q=" + urllib.parse.quote(query)
            return (f"Sir, '{query}' search kar raha hoon...",
                    {"type": "navigate", "url": url})

        # ── Pause ─────────────────────────────────────────────────────────
        if _PAUSE_CMD.search(text):
            return ("Sir, music pause kar diya.", {"type": "media", "action": "play_pause"})

        # ── Resume ────────────────────────────────────────────────────────
        if _RESUME_CMD.search(text):
            return ("Sir, music resume kar diya.", {"type": "media", "action": "play_pause"})

        # ── Next track ────────────────────────────────────────────────────
        if _NEXT_CMD.search(text):
            return ("Sir, next track.", {"type": "media", "action": "next"})

        # ── Previous track ────────────────────────────────────────────────
        if _PREV_CMD.search(text):
            return ("Sir, previous track.", {"type": "media", "action": "prev"})

        # ── Open browser ──────────────────────────────────────────────────
        if _OPEN_BROWSER_CMD.search(text):
            return ("Sir, browser khol raha hoon.",
                    {"type": "navigate", "url": "https://www.google.com"})

        return None

    # ── Target extraction ─────────────────────────────────────────────────────

    def _extract_target(self, text: str) -> str | None:
        m = _VERB_BEFORE.search(text)
        if m:
            return m.group(1)
        m = _VERB_AFTER.search(text)
        if m:
            return m.group(1)
        return None

    # ── Resolution ────────────────────────────────────────────────────────────

    def _resolve(self, target: str) -> str:
        # 1 — exact match
        if target in _APPS:
            return self._launch(*_APPS[target], target)

        # 2 — partial / substring match (longest key wins)
        best_key = max(
            (k for k in _APPS if k in target or target in k),
            key=len,
            default=None,
        )
        if best_key:
            return self._launch(*_APPS[best_key], best_key)

        # 3 — file path on disk
        expanded = os.path.expandvars(os.path.expanduser(target))
        if os.path.exists(expanded):
            try:
                os.startfile(expanded)
                return f"Sir, '{os.path.basename(expanded)}' khol diya."
            except Exception as e:
                return f"Sir, file nahi khuli: {e}"

        # 4 — URL
        if any(target.startswith(p) for p in ("http://", "https://", "www.")):
            url = target if target.startswith("http") else f"https://{target}"
            webbrowser.open(url)
            return f"Sir, {url} browser mein open kar diya."

        # 5 — unknown — report back so AI doesn't hallucinate
        return (f"Sir, '{target}' mujhe system mein nahi mila. "
                f"Correct naam batao ya manually open karo.")

    # ── Launcher ─────────────────────────────────────────────────────────────

    def _launch(self, kind: str, target: str, name: str) -> str:
        try:
            if kind == "url":
                webbrowser.open(target)
            elif kind == "folder":
                os.startfile(target)
            elif kind == "shell":
                # Strip any legacy "start " prefix — we handle it explicitly below
                clean = target.strip()
                if clean.lower().startswith("start "):
                    clean = clean[6:].strip()

                # Protocol URLs (whatsapp:, spotify:, ms-settings:, etc.) — use ShellExecute
                if re.search(r'^[a-z][a-z0-9+\-.]*:', clean, re.IGNORECASE):
                    os.startfile(clean)
                else:
                    # Use cmd's `start` to find Windows-registered apps even when
                    # they're not on the system PATH (Chrome, Discord, VS Code, etc.)
                    subprocess.Popen(
                        ['cmd', '/c', 'start', '', clean],
                        stdin=subprocess.DEVNULL,
                        stdout=subprocess.DEVNULL,
                        stderr=subprocess.DEVNULL,
                    )
            return f"Sir, {name} khol raha hoon..."
        except Exception as e:
            return f"Sir, {name} nahi khula: {e}"
