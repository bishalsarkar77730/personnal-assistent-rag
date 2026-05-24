# Premium QSS (Qt Style Sheet) for Jarvis Assistant — Sci-Fi Edition

DARK_THEME_STYLE = """
/* ── Global ─────────────────────────────────────────────────────────────── */
QMainWindow {
    background-color: #030912;
}

QWidget {
    font-family: 'Segoe UI', -apple-system, BlinkMacSystemFont, Roboto, sans-serif;
    color: #C8D8E8;
    font-size: 13px;
}

/* ── Side Panels ─────────────────────────────────────────────────────────── */
QFrame#sidebarFrame {
    background-color: #080F1E;
    border: 1px solid #0D2A45;
    border-radius: 12px;
}

QFrame#controlFrame {
    background-color: #07101C;
    border: 1px solid #0A2238;
    border-radius: 12px;
}

QFrame#arcReactorContainer {
    background-color: #040C18;
    border: 1px solid #0D2A45;
    border-top: 1px solid #00C8E8;
    border-radius: 14px;
}

/* ── System Stats Card ────────────────────────────────────────────────────── */
QFrame#statsFrame {
    background-color: #06101C;
    border: 1px solid #0A2A40;
    border-radius: 10px;
}

/* ── Web Scanner Panel ────────────────────────────────────────────────────── */
QFrame#scannerFrame {
    background-color: #010A14;
    border: 1px solid #00E5FF;
    border-radius: 8px;
}

/* ── ScrollBars ──────────────────────────────────────────────────────────── */
QScrollBar:vertical {
    border: none;
    background: #060D18;
    width: 5px;
    margin: 0px;
    border-radius: 2px;
}

QScrollBar::handle:vertical {
    background: #1A3A5C;
    min-height: 20px;
    border-radius: 2px;
}

QScrollBar::handle:vertical:hover {
    background: #00C8E8;
}

QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical {
    border: none;
    background: none;
}

/* ── Chat Input Field ────────────────────────────────────────────────────── */
QLineEdit#chatInput {
    background-color: #060F1C;
    border: 1px solid #0D2A45;
    border-radius: 20px;
    padding: 10px 16px;
    color: #E8F4FF;
    font-size: 14px;
    selection-background-color: #00A8CC;
}

QLineEdit#chatInput:focus {
    border: 1px solid #00E5FF;
    background-color: #071525;
    color: #FFFFFF;
}

/* ── Settings Input ──────────────────────────────────────────────────────── */
QLineEdit#apiKeyInput {
    background-color: #060F1C;
    border: 1px solid #0D2A45;
    border-radius: 6px;
    padding: 6px 10px;
    color: #E8F4FF;
    font-size: 12px;
}

QLineEdit#apiKeyInput:focus {
    border: 1px solid #00E5FF;
}

/* ── Chat Display & Console ──────────────────────────────────────────────── */
QTextEdit#chatDisplay {
    background-color: #040B14;
    border: 1px solid #0A2238;
    border-radius: 10px;
    padding: 10px;
    font-family: 'Segoe UI', sans-serif;
    font-size: 13px;
    line-height: 150%;
    selection-background-color: #00A8CC;
}

QTextEdit#consoleLogs {
    background-color: #040B14;
    border: 1px solid #0A2238;
    border-radius: 8px;
    padding: 8px;
    font-family: 'Consolas', 'Fira Code', monospace;
    font-size: 11px;
    color: #2EB8D8;
    line-height: 140%;
}

/* ── Labels & Headers ────────────────────────────────────────────────────── */
QLabel#sectionHeader {
    color: #00E5FF;
    font-family: 'Consolas', monospace;
    font-weight: bold;
    font-size: 11px;
    letter-spacing: 3px;
}

QLabel#titleLabel {
    color: #F0F8FF;
    font-family: 'Consolas', monospace;
    font-weight: bold;
    font-size: 18px;
    letter-spacing: 4px;
}

QLabel#statLabel {
    color: #4A7A9B;
    font-family: 'Consolas', monospace;
    font-size: 10px;
    letter-spacing: 1px;
}

/* ── Default Push Buttons ─────────────────────────────────────────────────── */
QPushButton {
    background-color: #0C1E30;
    border: 1px solid #1A3A5C;
    color: #C8D8E8;
    padding: 8px 16px;
    border-radius: 6px;
    font-weight: 600;
    font-size: 12px;
}

QPushButton:hover {
    background-color: #122840;
    border: 1px solid #00B8D4;
    color: #FFFFFF;
}

QPushButton:pressed {
    background-color: #061018;
    border: 1px solid #00E5FF;
}

/* ── Neon Transmit Button ─────────────────────────────────────────────────── */
QPushButton#actionButton {
    background: qlineargradient(x1:0, y1:0, x2:1, y2:0,
        stop:0 #006080, stop:0.4 #00A8CC, stop:1 #0070A0);
    border: 1px solid #00E5FF;
    color: #E8FEFF;
    border-radius: 20px;
    padding: 10px 22px;
    font-family: 'Consolas', monospace;
    font-weight: bold;
    font-size: 12px;
    letter-spacing: 2px;
}

QPushButton#actionButton:hover {
    background: qlineargradient(x1:0, y1:0, x2:1, y2:0,
        stop:0 #00A0C8, stop:0.5 #00D8F0, stop:1 #00A0C8);
    border: 1px solid #00FFFF;
    color: #FFFFFF;
}

QPushButton#actionButton:pressed {
    background: #004A68;
    border: 1px solid #00C8E8;
}

/* ── Train Button ─────────────────────────────────────────────────────────── */
QPushButton#trainButton {
    background-color: #041624;
    border: 1px solid #00C8E8;
    color: #00C8E8;
    border-radius: 6px;
    font-family: 'Consolas', monospace;
    font-weight: bold;
    font-size: 11px;
    letter-spacing: 1px;
    padding: 6px 12px;
}

QPushButton#trainButton:hover {
    background-color: #00C8E8;
    color: #030912;
    border: 1px solid #00FFFF;
}

QPushButton#trainButton:pressed {
    background-color: #008CAA;
}

/* ── Icon Buttons (mic / speaker) ─────────────────────────────────────────── */
QPushButton#iconButton {
    background-color: #0C1E30;
    border: 1px solid #1A3A5C;
    border-radius: 17px;
    color: #C8D8E8;
    font-size: 16px;
    min-width: 34px;
    max-width: 34px;
    min-height: 34px;
    max-height: 34px;
    padding: 0px;
}

QPushButton#iconButton:hover {
    background-color: #122840;
    border: 1px solid #00E5FF;
    color: #FFFFFF;
}

QPushButton#iconButton:pressed {
    background-color: #060F1C;
    border: 1px solid #00FFFF;
}

QPushButton#iconButton:disabled {
    background-color: #060C14;
    border: 1px solid #0A1E30;
    color: #1A3A5C;
}

/* ── Progress Bars ────────────────────────────────────────────────────────── */
QProgressBar {
    background-color: #0A1E30;
    border: 1px solid #1A3A5C;
    border-radius: 4px;
    text-align: center;
    color: #C8D8E8;
    font-family: 'Consolas', monospace;
    font-weight: bold;
    font-size: 10px;
}

QProgressBar::chunk {
    background: qlineargradient(x1:0, y1:0, x2:1, y2:0,
        stop:0 #006888, stop:1 #00C8E8);
    border-radius: 3px;
}

QProgressBar#cpuProgress::chunk {
    background: qlineargradient(x1:0, y1:0, x2:1, y2:0,
        stop:0 #0060A0, stop:1 #2EB8D8);
}

QProgressBar#ramProgress::chunk {
    background: qlineargradient(x1:0, y1:0, x2:1, y2:0,
        stop:0 #4A0090, stop:1 #8060E8);
}

/* ── Splitter Handle ─────────────────────────────────────────────────────── */
QSplitter::handle {
    background-color: #0A2238;
    width: 2px;
}

QSplitter::handle:hover {
    background-color: #00C8E8;
}
"""


def get_user_bubble(text: str) -> str:
    """User bubble — left side."""
    return (
        '<table width="100%" border="0" cellpadding="0" cellspacing="6">'
        '<tr>'
        '<td width="62%" valign="top" style="padding: 2px 12px 2px 2px;">'
        '<table border="0" cellpadding="10" cellspacing="0" width="100%"'
        ' style="background-color:#091A38; border-left: 3px solid #2A6FD4;'
        ' border-bottom: 1px solid #1A3A6A; border-radius: 2px;">'
        '<tr><td>'
        '<p style="margin:0 0 4px 0; color:#5A9FE8; font-size:9px;'
        ' font-weight:bold; font-family:Consolas; letter-spacing:3px;">'
        '▸ YOU</p>'
        f'<p style="margin:0; color:#D8EEFF; font-size:13px;'
        f' font-family:Segoe UI, sans-serif; line-height:150%;">{text}</p>'
        '</td></tr></table>'
        '</td>'
        '<td width="38%"></td>'
        '</tr></table>'
    )


def get_jarvis_bubble(text: str) -> str:
    """JARVIS bubble — right side."""
    formatted = text.replace('\n', '<br/>')
    return (
        '<table width="100%" border="0" cellpadding="0" cellspacing="6">'
        '<tr>'
        '<td width="38%"></td>'
        '<td width="62%" valign="top" style="padding: 2px 2px 2px 12px;">'
        '<table border="0" cellpadding="10" cellspacing="0" width="100%"'
        ' style="background-color:#030E1C; border-right: 3px solid #00C8E8;'
        ' border-bottom: 1px solid #004A68; border-radius: 2px;">'
        '<tr><td>'
        '<p style="margin:0 0 4px 0; color:#00C8E8; font-size:9px;'
        ' font-weight:bold; font-family:Consolas; letter-spacing:3px;">'
        '◈ J.A.R.V.I.S</p>'
        f'<p style="margin:0; color:#C8E8F8; font-size:13px;'
        f' font-family:Segoe UI, sans-serif; line-height:150%;">{formatted}</p>'
        '</td></tr></table>'
        '</td>'
        '</tr></table>'
    )


def get_searching_bubble(query: str) -> str:
    """Futuristic web-search indicator — right side."""
    short_q = query[:50] + ('...' if len(query) > 50 else '')
    return (
        '<table width="100%" border="0" cellpadding="0" cellspacing="6">'
        '<tr>'
        '<td width="20%"></td>'
        '<td width="80%" valign="top" style="padding: 2px 2px 2px 12px;">'
        '<table border="0" cellpadding="10" cellspacing="0" width="100%"'
        ' style="background-color:#010A14; border: 1px solid #00C8E8;'
        ' border-right: 3px solid #00E5FF; border-radius: 2px;">'
        '<tr><td>'
        '<p style="margin:0 0 5px 0; color:#00E5FF; font-size:9px;'
        ' font-weight:bold; font-family:Consolas; letter-spacing:4px;">'
        '▶▶ NEURAL UPLINK ACTIVE</p>'
        '<p style="margin:0 0 3px 0; color:#2A8AAA; font-size:10px;'
        ' font-family:Consolas;">'
        '⬡  SCANNING GLOBAL KNOWLEDGE GRID</p>'
        f'<p style="margin:0 0 3px 0; color:#1A4A6A; font-size:9px;'
        f' font-family:Consolas;">'
        f'▶▶ QUERY &nbsp;›&nbsp; <font color="#2A6A8A">{short_q}</font></p>'
        '<p style="margin:0; color:#0A2A40; font-size:9px; font-family:Consolas;">'
        '─── RETRIEVING LIVE DATA ───</p>'
        '</td></tr></table>'
        '</td>'
        '</tr></table>'
    )
