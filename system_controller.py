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
    r'open\s+karo?|start\s+karo?|band\s+karo?)\b',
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
    """Intercepts open/launch commands and executes them on Windows."""

    def handle_command(self, text: str) -> str | None:
        """
        Returns a Hinglish response if a system command was found+executed,
        or None if the message is not a system command (let the AI handle it).
        """
        target = self._extract_target(text)
        if not target:
            return None
        return self._resolve(target.strip().lower())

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
