"""
JARVIS Internal Neural Browser
Chromium-based embedded browser — persistent login + media autoplay.
"""

import os
from PyQt6.QtWidgets import (
    QMainWindow, QWidget, QVBoxLayout, QHBoxLayout,
    QPushButton, QLineEdit, QLabel, QProgressBar, QFrame
)
from PyQt6.QtWebEngineWidgets import QWebEngineView
from PyQt6.QtWebEngineCore import (
    QWebEngineSettings, QWebEngineProfile, QWebEnginePage
)
from PyQt6.QtCore import QUrl, QTimer
from PyQt6.QtGui import QKeySequence, QShortcut


# ── JavaScript for media control ───────────────────────────────────────────────

_JS_PLAY_PAUSE = """
(function(){
    var b = document.querySelector('.ytp-play-button')
         || document.querySelector('.play-pause-button')
         || document.querySelector('[aria-label*="Pause"]')
         || document.querySelector('[aria-label*="Play"]')
         || document.querySelector('button[title*="Pause"]')
         || document.querySelector('button[title*="Play"]');
    if(b){ b.click(); return 'yt'; }
    var s = document.querySelector('[data-testid="control-button-playpause"]');
    if(s){ s.click(); return 'spotify'; }
    var m = document.querySelector('video') || document.querySelector('audio');
    if(m){ if(m.paused) m.play(); else m.pause(); return 'html5'; }
    return 'none';
})();
"""

_JS_NEXT = """
(function(){
    var b = document.querySelector('.ytp-next-button')
         || document.querySelector('[data-testid="control-button-skip-forward"]')
         || document.querySelector('[aria-label*="Next"]')
         || document.querySelector('[title*="Next"]');
    if(b){ b.click(); }
})();
"""

_JS_PREV = """
(function(){
    var b = document.querySelector('.ytp-prev-button')
         || document.querySelector('[data-testid="control-button-skip-back"]')
         || document.querySelector('[aria-label*="Previous"]')
         || document.querySelector('[title*="Previous"]');
    if(b){ b.click(); }
})();
"""

# Auto-play: polls every 500 ms for up to 15 s, clicks the first visible play button.
# Covers YouTube Music search results, artist pages, and regular YouTube.
_JS_AUTOPLAY = """
(function(){
    var tried = 0;
    var selectors = [
        // YT Music: play button hovering over first search result card
        'ytmusic-shelf-renderer ytmusic-responsive-list-item-renderer:first-child ytmusic-play-button-renderer button',
        // YT Music: first item in any shelf
        'ytmusic-responsive-list-item-renderer:first-child ytmusic-play-button-renderer button',
        // YT Music: card row / two-row item
        'ytmusic-two-row-item-renderer:first-child ytmusic-play-button-renderer button',
        // YT Music: Play All / Shuffle button on artist/album page
        'ytmusic-play-button-renderer button[aria-label*="Shuffle"]',
        'ytmusic-play-button-renderer button[aria-label*="Play"]',
        // Regular YouTube: click first video title link
        'ytd-video-renderer:first-child a#video-title',
        'ytd-rich-item-renderer:first-child a#video-title',
        // Fallback generic play button
        '.ytp-play-button',
    ];
    var t = setInterval(function(){
        tried++;
        for(var i=0;i<selectors.length;i++){
            var el = document.querySelector(selectors[i]);
            if(el && el.getBoundingClientRect().width > 0){
                el.click();
                clearInterval(t);
                return;
            }
        }
        if(tried >= 30) clearInterval(t);   // give up after 15 s
    }, 500);
})();
"""

# ── Stylesheet ─────────────────────────────────────────────────────────────────

_STYLE = """
QMainWindow, QWidget { background-color: #030912; color: #C8D8E8; }
QFrame#navBar {
    background-color: #060F1C;
    border-bottom: 1px solid #0D2A45;
}
QLineEdit#addressBar {
    background-color: #040B14;
    border: 1px solid #0D2A45;
    border-radius: 4px;
    padding: 5px 12px;
    color: #E8F4FF;
    font-family: Segoe UI, sans-serif;
    font-size: 12px;
}
QLineEdit#addressBar:focus { border: 1px solid #00C8E8; }
QPushButton {
    background-color: #0C1E30; border: 1px solid #1A3A5C;
    color: #C8D8E8; padding: 5px 8px; border-radius: 4px;
    font-size: 13px; font-weight: bold;
}
QPushButton:hover { background-color: #122840; border: 1px solid #00C8E8; color: #FFF; }
QPushButton:pressed { background-color: #060F1C; }
QPushButton#playPauseBtn {
    background-color: #004A68; border: 1px solid #00C8E8;
    color: #00E5FF; font-size: 15px; min-width: 36px; max-width: 36px;
}
QPushButton#playPauseBtn:hover { background-color: #00708A; color: #FFF; }
QProgressBar { background: #040B14; border: none; max-height: 2px; }
QProgressBar::chunk { background: #00C8E8; }
QLabel#titleLbl {
    color: #00C8E8; font-family: Consolas, monospace;
    font-size: 9px; font-weight: bold; letter-spacing: 3px;
}
"""


class BrowserWindow(QMainWindow):
    """JARVIS internal browser — dark themed, persistent login, media-aware."""

    HOME_URL   = "https://www.google.com"
    # Persistent profile name (Qt stores it under %APPDATA%\QtProject\...)
    _PROF_NAME = "jarvis_neural_browser"

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setWindowTitle("JARVIS  //  NEURAL BROWSER")
        self.resize(1100, 760)
        self.setMinimumSize(700, 500)
        self.setStyleSheet(_STYLE)

        self._autoplay_pending = False   # set True when JARVIS sends a play command
        self._setup_profile()
        self._setup_ui()
        self._setup_shortcuts()

    # ── Persistent profile (keeps cookies / localStorage between sessions) ─────

    def _setup_profile(self):
        profile_dir = os.path.join(
            os.path.dirname(os.path.abspath(__file__)), "browser_data"
        )
        os.makedirs(profile_dir, exist_ok=True)

        self._profile = QWebEngineProfile(self._PROF_NAME)
        self._profile.setPersistentStoragePath(profile_dir)
        self._profile.setPersistentCookiesPolicy(
            QWebEngineProfile.PersistentCookiesPolicy.ForcePersistentCookies
        )
        self._profile.setHttpCacheType(
            QWebEngineProfile.HttpCacheType.DiskHttpCache
        )

    # ── UI construction ────────────────────────────────────────────────────────

    def _setup_ui(self):
        root = QWidget()
        self.setCentralWidget(root)
        root_layout = QVBoxLayout(root)
        root_layout.setContentsMargins(0, 0, 0, 0)
        root_layout.setSpacing(0)

        # Header
        header = QWidget()
        header.setStyleSheet("background:#030912; border-bottom:1px solid #0A2238;")
        h_lay = QHBoxLayout(header)
        h_lay.setContentsMargins(12, 5, 12, 5)
        lbl = QLabel("◈  JARVIS  //  NEURAL  BROWSER")
        lbl.setObjectName("titleLbl")
        h_lay.addWidget(lbl)
        h_lay.addStretch()
        self.page_title = QLabel("")
        self.page_title.setStyleSheet("color:#2A6A8A; font-size:10px; font-family:Segoe UI;")
        self.page_title.setMaximumWidth(500)
        h_lay.addWidget(self.page_title)
        root_layout.addWidget(header)

        # Nav bar
        nav_frame = QFrame()
        nav_frame.setObjectName("navBar")
        nav = QHBoxLayout(nav_frame)
        nav.setContentsMargins(8, 6, 8, 6)
        nav.setSpacing(5)

        self.btn_back = self._nav_btn("◀", "Back (Alt+Left)")
        self.btn_fwd  = self._nav_btn("▶", "Forward (Alt+Right)")
        self.btn_rel  = self._nav_btn("↺", "Reload (F5)")
        self.btn_home = self._nav_btn("⌂", "Home")

        self.btn_back.clicked.connect(lambda: self.view.back())
        self.btn_fwd.clicked.connect(lambda:  self.view.forward())
        self.btn_rel.clicked.connect(lambda:  self.view.reload())
        self.btn_home.clicked.connect(lambda: self.navigate(self.HOME_URL))

        self.address_bar = QLineEdit()
        self.address_bar.setObjectName("addressBar")
        self.address_bar.setPlaceholderText("Enter URL or search…")
        self.address_bar.returnPressed.connect(self._address_entered)

        btn_go = self._nav_btn("GO", "Navigate")
        btn_go.setFixedWidth(38)
        btn_go.clicked.connect(self._address_entered)

        self.btn_prev = self._nav_btn("⏮", "Previous track")
        self.btn_play = QPushButton("⏯")
        self.btn_play.setObjectName("playPauseBtn")
        self.btn_play.setFixedSize(36, 30)
        self.btn_play.setToolTip("Play / Pause")
        self.btn_play.clicked.connect(self.play_pause)
        self.btn_next = self._nav_btn("⏭", "Next track")

        self.btn_prev.clicked.connect(self.skip_prev)
        self.btn_next.clicked.connect(self.skip_next)

        for w in (self.btn_back, self.btn_fwd, self.btn_rel, self.btn_home):
            nav.addWidget(w)
        nav.addWidget(self.address_bar)
        nav.addWidget(btn_go)
        nav.addSpacing(10)
        for w in (self.btn_prev, self.btn_play, self.btn_next):
            nav.addWidget(w)
        root_layout.addWidget(nav_frame)

        # Loading bar
        self.load_bar = QProgressBar()
        self.load_bar.setFixedHeight(2)
        self.load_bar.setTextVisible(False)
        self.load_bar.hide()
        root_layout.addWidget(self.load_bar)

        # Web view — wired to persistent profile
        self.view = QWebEngineView()
        self._page = QWebEnginePage(self._profile, self.view)
        self.view.setPage(self._page)

        settings = self._page.settings()
        settings.setAttribute(QWebEngineSettings.WebAttribute.PlaybackRequiresUserGesture, False)
        settings.setAttribute(QWebEngineSettings.WebAttribute.JavascriptEnabled, True)
        settings.setAttribute(QWebEngineSettings.WebAttribute.JavascriptCanOpenWindows, True)
        settings.setAttribute(QWebEngineSettings.WebAttribute.LocalStorageEnabled, True)

        self.view.urlChanged.connect(self._url_changed)
        self.view.titleChanged.connect(self._title_changed)
        self.view.loadStarted.connect(self._load_started)
        self.view.loadFinished.connect(self._load_finished)
        root_layout.addWidget(self.view)

        self.navigate(self.HOME_URL)

    def _nav_btn(self, text: str, tip: str) -> QPushButton:
        b = QPushButton(text)
        b.setFixedSize(30, 30)
        b.setToolTip(tip)
        return b

    def _setup_shortcuts(self):
        QShortcut(QKeySequence("F5"),       self, lambda: self.view.reload())
        QShortcut(QKeySequence("Alt+Left"), self, lambda: self.view.back())
        QShortcut(QKeySequence("Alt+Right"),self, lambda: self.view.forward())
        QShortcut(QKeySequence("Ctrl+L"),   self,
                  lambda: (self.address_bar.setFocus(), self.address_bar.selectAll()))
        QShortcut(QKeySequence("Escape"),   self, self.hide)

    # ── Public API ─────────────────────────────────────────────────────────────

    def navigate(self, url: str):
        """Navigate to URL; plain text → Google search."""
        if not url.startswith(("http://", "https://")):
            import urllib.parse
            url = "https://www.google.com/search?q=" + urllib.parse.quote(url)
        self.view.setUrl(QUrl(url))
        self.show()
        self.raise_()
        self.activateWindow()

    def navigate_and_play(self, url: str):
        """Navigate then auto-click the first play button once the page loads."""
        self._autoplay_pending = True
        self.navigate(url)

    def play_pause(self):
        self._page.runJavaScript(_JS_PLAY_PAUSE)

    def skip_next(self):
        self._page.runJavaScript(_JS_NEXT)

    def skip_prev(self):
        self._page.runJavaScript(_JS_PREV)

    # ── Internal slots ─────────────────────────────────────────────────────────

    def _address_entered(self):
        self.navigate(self.address_bar.text().strip())

    def _url_changed(self, url: QUrl):
        self.address_bar.setText(url.toString())

    def _title_changed(self, title: str):
        self.setWindowTitle(f"JARVIS  //  {title[:70]}")
        self.page_title.setText(title[:60] + ("…" if len(title) > 60 else ""))

    def _load_started(self):
        self.load_bar.setRange(0, 0)  # indeterminate spin
        self.load_bar.show()

    def _load_finished(self, ok: bool):
        self.load_bar.setRange(0, 1)
        self.load_bar.setValue(1)
        self.load_bar.hide()
        if self._autoplay_pending and ok:
            self._autoplay_pending = False
            # YouTube Music / YouTube need 2-3 s for their JS framework to render.
            # Inject the poller after that delay.
            QTimer.singleShot(2500, lambda: self._page.runJavaScript(_JS_AUTOPLAY))
