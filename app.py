import sys
import os
import math
import time
import psutil
from datetime import datetime
from PyQt6.QtCore import Qt, QTimer, QThread, pyqtSignal, QUrl, QPointF
from PyQt6.QtWidgets import (
    QApplication, QMainWindow, QWidget, QVBoxLayout, QHBoxLayout,
    QLabel, QLineEdit, QPushButton, QTextEdit, QProgressBar, QFrame,
    QSplitter, QSizePolicy
)
from PyQt6.QtGui import (
    QPainter, QColor, QPen, QBrush, QRadialGradient, QPolygonF, QTextCursor
)
from PyQt6.QtMultimedia import QMediaPlayer, QAudioOutput

# Import local modules
import styles
from gemini_client import SmartAIClient
from local_model_trainer import LoRAMoETrainerThread
from voice_engine import VoiceEngine
from rag_engine import RAGEngine
from web_search import WebSearcher
from system_controller import SystemController
from browser_window import BrowserWindow

# Try importing SpeechRecognition and PyAudio for voice input
HAS_SPEECH = False
try:
    import speech_recognition as sr
    HAS_SPEECH = True
except ImportError:
    HAS_SPEECH = False


# ==========================================
# Worker Thread for Always-On Wake Word Listener
# ==========================================
class ContinuousListenerWorker(QThread):
    """Always-on listener. Only forwards speech to Gemini after hearing 'Jarvis'."""
    command_detected = pyqtSignal(str)
    wake_word_detected = pyqtSignal()
    listening_idle = pyqtSignal()
    log_emitted = pyqtSignal(str)

    WAKE_WORDS = ["jarvis", "hey jarvis", "ok jarvis", "जार्विस"]

    def __init__(self, language="hi-IN"):
        super().__init__()
        self.language = language
        self._running = True
        self._paused = False
        self._stop_bg = None
        self._awaiting_command = False
        self._active_until = 0.0  # epoch time until active-listen window expires
        self._recognizer = sr.Recognizer()
        self._recognizer.dynamic_energy_threshold = True
        self._recognizer.pause_threshold = 0.8

    def set_active_listening(self, seconds: float):
        """After a JARVIS response, accept any speech as a command for `seconds`."""
        self._active_until = time.time() + seconds

    def pause(self):
        self._paused = True

    def resume(self):
        self._paused = False
        self._awaiting_command = False  # discard any stale wake-word state

    def stop(self):
        self._running = False
        if self._stop_bg:
            self._stop_bg(wait_for_stop=False)

    def _on_audio(self, recognizer, audio):
        if self._paused or not self._running:
            return
        try:
            text = recognizer.recognize_google(audio, language=self.language).lower().strip()
            if not text:
                return

            # Post-response active-listen window: no wake word needed
            if time.time() < self._active_until:
                self._active_until = 0.0
                self.command_detected.emit(text)
                return

            if self._awaiting_command:
                self._awaiting_command = False
                self.command_detected.emit(text)
                return

            if any(w in text for w in self.WAKE_WORDS):
                command = text
                for w in self.WAKE_WORDS:
                    command = command.replace(w, "").strip(" ,.")
                if command:
                    self.command_detected.emit(command)
                else:
                    self._awaiting_command = True
                    self.wake_word_detected.emit()

        except sr.UnknownValueError:
            if self._awaiting_command:
                self._awaiting_command = False
                self.listening_idle.emit()
        except sr.RequestError as e:
            self.log_emitted.emit(f"[Voice] API error: {e}")
            if self._awaiting_command:
                self._awaiting_command = False
                self.listening_idle.emit()

    def run(self):
        if not HAS_SPEECH:
            self.log_emitted.emit("[Voice] SpeechRecognition/PyAudio not available.")
            return
        try:
            mic = sr.Microphone()
            with mic as source:
                self._recognizer.adjust_for_ambient_noise(source, duration=1.0)
            self.log_emitted.emit("[Voice] Always-on listener active. Say 'Jarvis' to activate.")
            self._stop_bg = self._recognizer.listen_in_background(mic, self._on_audio, phrase_time_limit=8)
            while self._running:
                self.msleep(200)
        except Exception as e:
            self.log_emitted.emit(f"[Voice] Listener failed: {str(e)}")
        finally:
            if self._stop_bg:
                self._stop_bg(wait_for_stop=False)


# ==========================================
# Worker Thread for Background TTS Generation
# ==========================================
class TTSWorker(QThread):
    audio_ready = pyqtSignal(str)   # empty string = pyttsx3 handled it
    error_occurred = pyqtSignal(str)

    def __init__(self, text: str, voice_engine: VoiceEngine):
        super().__init__()
        self.text = text
        self.voice_engine = voice_engine

    def run(self):
        try:
            # edge-tts returns a file path; gTTS fallback also returns a path
            path = self.voice_engine.speak_local(self.text)
            if not path:
                path = self.voice_engine.generate_speech(self.text)
            if path:
                self.audio_ready.emit(path)
            else:
                self.error_occurred.emit("Speech synthesis failed.")
        except Exception as e:
            self.error_occurred.emit(str(e))


# ==========================================
# Custom Animated Arc Reactor Widget
# ==========================================
class ArcReactorWidget(QWidget):
    """
    A custom animated widget representing Jarvis's "Arc Reactor".
    Rotates segments and pulses dynamically based on the state:
    - "idle": slow rotation, gentle pulse (neon blue)
    - "thinking": fast rotation, high-frequency pulse (neon cyan/white)
    - "listening": fluctuating, pulsing ring (neon orange/amber)
    - "training": moderate rotation, shifting colors (neon blue to magenta)
    """
    def __init__(self, parent=None):
        super().__init__(parent)
        self.setMinimumSize(180, 180)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        
        # State management
        self.state = "idle"  # "idle", "thinking", "listening", "training"
        self.angle = 0.0
        self.pulse_phase = 0.0
        self.color_shift = 0.0
        
        # Animation timer (approx 33 FPS)
        self.timer = QTimer(self)
        self.timer.timeout.connect(self.update_animation)
        self.timer.start(30)

    def set_state(self, state):
        if state in ["idle", "thinking", "listening", "training"]:
            self.state = state

    def update_animation(self):
        # Update rotation angle based on state
        if self.state == "thinking":
            self.angle += 4.0
            self.pulse_phase += 0.25
        elif self.state == "listening":
            self.angle -= 3.0  # Counter-clockwise listening rotation
            self.pulse_phase += 0.4  # Flashing pulse
        elif self.state == "training":
            self.angle += 2.0
            self.pulse_phase += 0.15
            self.color_shift = (self.color_shift + 0.02) % (2 * math.pi)
        else:  # "idle"
            self.angle += 1.0
            self.pulse_phase += 0.08
            
        self.angle %= 360.0
        self.update()  # Trigger paintEvent

    def paintEvent(self, event):
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        
        width = self.width()
        height = self.height()
        center_x = width / 2
        center_y = height / 2
        radius = min(width, height) / 2 - 15
        
        # Base colors based on state
        if self.state == "thinking":
            base_color = QColor(0, 242, 254)  # Cyan
            core_color = QColor(248, 250, 252) # White-ish
        elif self.state == "listening":
            base_color = QColor(245, 158, 11)   # Glowing Orange/Amber
            core_color = QColor(254, 243, 199)  # Light Amber
        elif self.state == "training":
            # Oscillate between deep blue and purple/magenta during training
            factor = (math.sin(self.color_shift) + 1.0) / 2.0
            r = int(0 * (1 - factor) + 220 * factor)
            g = int(242 * (1 - factor) + 0 * factor)
            b = int(254 * (1 - factor) + 254 * factor)
            base_color = QColor(r, g, b)
            core_color = QColor(255, 255, 255)
        else:
            base_color = QColor(0, 180, 216)   # Neon Blue
            core_color = QColor(224, 242, 254)  # Light Ice Blue
            
        # Draw background glow
        pulse_scale = 1.0 + 0.08 * math.sin(self.pulse_phase)
        glow_grad = QRadialGradient(center_x, center_y, radius)
        glow_color = QColor(base_color.red(), base_color.green(), base_color.blue(), int(40 * pulse_scale))
        glow_grad.setColorAt(0, glow_color)
        glow_grad.setColorAt(0.8, QColor(base_color.red(), base_color.green(), base_color.blue(), 5))
        glow_grad.setColorAt(1, QColor(0, 0, 0, 0))
        painter.setBrush(QBrush(glow_grad))
        painter.setPen(Qt.PenStyle.NoPen)
        painter.drawEllipse(int(center_x - radius), int(center_y - radius), int(radius * 2), int(radius * 2))
        
        # Save painter state to do transformations from center
        painter.save()
        painter.translate(center_x, center_y)
        
        # 1. Draw outer glowing ring
        outer_pen = QPen(QColor(base_color.red(), base_color.green(), base_color.blue(), 80), 2)
        painter.setPen(outer_pen)
        painter.setBrush(Qt.BrushStyle.NoBrush)
        painter.drawEllipse(int(-radius), int(-radius), int(radius * 2), int(radius * 2))
        
        # 2. Draw rotating segmented ring (12 arcs)
        painter.rotate(self.angle)
        seg_pen = QPen(base_color, 4)
        painter.setPen(seg_pen)
        for i in range(12):
            # Draw a 20-degree arc with a 10-degree gap
            painter.drawArc(
                int(-radius + 6), int(-radius + 6), int((radius - 6) * 2), int((radius - 6) * 2),
                i * 30 * 16, 20 * 16
            )
            
        # 3. Draw copper/energy coils (10 trapezoids arranged radially)
        painter.rotate(-self.angle * 1.5)  # Counter rotate slightly faster
        coil_brush = QBrush(QColor(245, 158, 11, 200) if self.state not in ["thinking", "listening"] else base_color)
        coil_pen = QPen(base_color, 1)
        for i in range(10):
            painter.rotate(36)
            # Create a trapezoid representing a coil element
            poly = QPolygonF()
            poly.append(QPointF(-6, -int(radius * 0.75)))
            poly.append(QPointF(6, -int(radius * 0.75)))
            poly.append(QPointF(4, -int(radius * 0.55)))
            poly.append(QPointF(-4, -int(radius * 0.55)))
            
            painter.setPen(coil_pen)
            painter.setBrush(coil_brush)
            painter.drawPolygon(poly)
            
        # 4. Draw inner active frame
        painter.rotate(self.angle * 0.5)
        inner_pen = QPen(base_color, 2)
        painter.setPen(inner_pen)
        painter.setBrush(Qt.BrushStyle.NoBrush)
        painter.drawEllipse(int(-radius * 0.45), int(-radius * 0.45), int(radius * 0.9), int(radius * 0.9))
        
        # 5. Draw inner triangular teeth (Arc Reactor core housing)
        for i in range(3):
            painter.rotate(120)
            poly = QPolygonF()
            poly.append(QPointF(0, -int(radius * 0.45)))
            poly.append(QPointF(8, -int(radius * 0.35)))
            poly.append(QPointF(-8, -int(radius * 0.35)))
            painter.setBrush(QBrush(base_color))
            painter.drawPolygon(poly)
            
        # Restore coordinates
        painter.restore()
        
        # 6. Draw central glowing core (pulsing)
        core_radius = radius * 0.28 * pulse_scale
        core_grad = QRadialGradient(center_x, center_y, core_radius)
        core_grad.setColorAt(0, core_color)
        core_grad.setColorAt(0.3, QColor(base_color.red(), base_color.green(), base_color.blue(), 230))
        core_grad.setColorAt(0.8, QColor(base_color.red(), base_color.green(), base_color.blue(), 100))
        core_grad.setColorAt(1.0, QColor(0, 0, 0, 0))
        
        painter.setBrush(QBrush(core_grad))
        painter.setPen(Qt.PenStyle.NoPen)
        painter.drawEllipse(int(center_x - core_radius), int(center_y - core_radius), int(core_radius * 2), int(core_radius * 2))


# ==========================================
# Worker Thread for Gemini API Queries
# ==========================================
class MusicSearchWorker(QThread):
    """Searches YouTube Music for a query and emits the direct watch URL."""
    url_ready = pyqtSignal(str)   # emits https://music.youtube.com/watch?v=ID

    def __init__(self, query: str):
        super().__init__()
        self.query = query

    def run(self):
        try:
            from ytmusicapi import YTMusic
            ytm = YTMusic()
            results = ytm.search(self.query, filter="songs", limit=3)
            if results:
                vid = results[0].get("videoId")
                if vid:
                    self.url_ready.emit(f"https://music.youtube.com/watch?v={vid}")
                    return
            # No song result — try videos
            results = ytm.search(self.query, limit=1)
            if results:
                vid = results[0].get("videoId")
                if vid:
                    self.url_ready.emit(f"https://music.youtube.com/watch?v={vid}")
                    return
        except Exception:
            pass
        # Fallback: regular YouTube search (browser's autoplay JS handles the click)
        import urllib.parse
        self.url_ready.emit(
            "https://www.youtube.com/results?search_query=" + urllib.parse.quote(self.query)
        )


class GeminiWorker(QThread):
    chunk_ready = pyqtSignal(str)
    response_ready = pyqtSignal(str)

    def __init__(self, client: SmartAIClient, message: str):
        super().__init__()
        self.client = client
        self.message = message

    def run(self):
        full = ""
        for chunk in self.client.stream_message(self.message):
            full += chunk
            self.chunk_ready.emit(chunk)
        self.response_ready.emit(full)


# ==========================================
# Main Jarvis GUI Application Window
# ==========================================
# ==========================================
# Sci-Fi Web Scanner Panel
# ==========================================
class WebScannerPanel(QFrame):
    """Animated terminal panel shown while JARVIS browses the web."""

    _LINES = [
        "▶▶  NEURAL UPLINK ESTABLISHED",
        "⬡   ROUTING VIA SECURE NODES",
        "⬡   QUERY VECTORIZED & ENCODED",
        "⬡   HANDSHAKE: search.duckduckgo.com",
        "⬡   HTML FRAGMENTS STREAMING IN",
        "⬡   SEMANTIC EXTRACTION ACTIVE",
        "►   CROSS-REF: GLOBAL KNOWLEDGE MATRIX",
        "⬡   FILTERING NOISE / HALLUCINATIONS",
        "►   INDEXING CONTEXT VECTORS",
        "►   COMPILING INTELLIGENCE PACKAGE",
    ]

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setObjectName("scannerFrame")
        self._timer = QTimer(self)
        self._timer.timeout.connect(self._tick)
        self._idx = 0
        self._setup_ui()
        self.hide()

    def _setup_ui(self):
        layout = QVBoxLayout(self)
        layout.setContentsMargins(10, 8, 10, 8)
        layout.setSpacing(4)

        header_row = QHBoxLayout()
        pulse = QLabel("●")
        pulse.setStyleSheet("color: #00F2FE; font-size: 9px;")
        title_lbl = QLabel("NEURAL  WEB  SCANNER")
        title_lbl.setStyleSheet(
            "color: #00F2FE; font-family: Consolas; font-size: 10px; "
            "font-weight: bold; letter-spacing: 3px;"
        )
        header_row.addWidget(pulse)
        header_row.addSpacing(4)
        header_row.addWidget(title_lbl)
        header_row.addStretch()
        layout.addLayout(header_row)

        self.query_lbl = QLabel("")
        self.query_lbl.setStyleSheet(
            "color: #334155; font-family: Consolas; font-size: 9px; padding-left: 2px;"
        )
        self.query_lbl.setWordWrap(True)
        layout.addWidget(self.query_lbl)

        self.feed = QTextEdit()
        self.feed.setReadOnly(True)
        self.feed.setFixedHeight(108)
        self.feed.setStyleSheet(
            "QTextEdit { background: #020810; border: 1px solid #0E3A5A; "
            "border-radius: 6px; color: #00F2FE; "
            "font-family: Consolas, monospace; font-size: 10px; padding: 4px; }"
        )
        layout.addWidget(self.feed)

        self.scan_bar = QProgressBar()
        self.scan_bar.setRange(0, 0)  # indeterminate
        self.scan_bar.setFixedHeight(3)
        self.scan_bar.setTextVisible(False)
        self.scan_bar.setStyleSheet(
            "QProgressBar { background: #0A1628; border: none; border-radius: 1px; }"
            "QProgressBar::chunk { background: #00F2FE; border-radius: 1px; }"
        )
        layout.addWidget(self.scan_bar)

    def start_scan(self, query: str):
        self.query_lbl.setText(f"SCANNING  ›  {query[:55]}")
        self.feed.clear()
        self._idx = 0
        self._timer.start(170)
        self.show()

    def stop_scan(self):
        self._timer.stop()
        ts = datetime.now().strftime('%H:%M:%S')
        self.feed.append(
            f'<span style="color:#10B981;">[{ts}]  ✓  SCAN COMPLETE — SYNTHESIZING RESPONSE</span>'
        )
        self.scan_bar.setRange(0, 1)
        self.scan_bar.setValue(1)
        QTimer.singleShot(700, self._reset_and_hide)

    def _reset_and_hide(self):
        self.scan_bar.setRange(0, 0)
        self.hide()

    def _tick(self):
        line = self._LINES[self._idx % len(self._LINES)]
        ts = datetime.now().strftime('%H:%M:%S')
        color = "#00F2FE" if line.startswith("⬡") else "#38BDF8"
        self.feed.insertHtml(
            f'<span style="color:#1E3A5F;">[{ts}]</span>'
            f'&nbsp;<span style="color:{color};">{line}</span><br>'
        )
        self.feed.verticalScrollBar().setValue(self.feed.verticalScrollBar().maximum())
        self._idx += 1
        if self._idx % len(self._LINES) == 0:
            self.feed.clear()


# ==========================================
# Main Jarvis GUI Application Window
# ==========================================
class JarvisMainWindow(QMainWindow):
    _web_search_ui_signal = pyqtSignal(str)  # thread-safe bridge for web search indicator

    def __init__(self):
        super().__init__()
        self.setWindowTitle("JARVIS // COGNITIVE AGENT INTERFACE")
        self.resize(1100, 750)
        self.setMinimumSize(950, 600)
        
        # Load style sheet
        self.setStyleSheet(styles.DARK_THEME_STYLE)
        
        # Initialize AI client, voice engine, RAG, web search, and system controller
        self.gemini_client = SmartAIClient(ollama_model="qwen2.5:7b")
        self.voice_engine = VoiceEngine()
        self.rag_engine = RAGEngine()
        self.web_searcher = WebSearcher()
        self.sys_controller = SystemController()
        self.gemini_client.rag = self.rag_engine
        self.gemini_client.searcher = self.web_searcher
        # Emit signal (thread-safe) so the worker thread can update the UI
        self.gemini_client.on_web_search = self._web_search_ui_signal.emit

        # Auto-configure Gemini from .env key
        self._gemini_key = os.getenv("GEMINI_API_KEY", "")
        
        # Setup audio player components for vocalization
        self.audio_player = QMediaPlayer()
        self.audio_output = QAudioOutput()
        self.audio_player.setAudioOutput(self.audio_output)
        self.voice_output_enabled = True  # Read aloud responses by default
        
        # Setup UI layouts
        self.setup_ui()
        
        # Start dynamic system stats monitor timer (every 1.5 seconds)
        self.stats_timer = QTimer(self)
        self.stats_timer.timeout.connect(self.update_system_stats)
        self.stats_timer.start(1500)
        
        # Threads
        self.trainer_thread = None
        self.continuous_listener = None
        self.tts_worker = None
        self._stream_buffer = ""
        self._stream_pos = None
        self._listening_after_response = False
        self._browser: BrowserWindow | None = None
        self._music_worker: MusicSearchWorker | None = None

        # Web search bubble: signal emitted from worker thread, handled safely in main thread
        self._web_search_ui_signal.connect(self._on_web_search_started)

        # Pause listener while Jarvis is speaking to avoid echo
        self.audio_player.playbackStateChanged.connect(self._on_playback_state_changed)

        # Add welcome message
        self.chat_display.insertHtml(
            styles.get_jarvis_bubble(
                "Systems online, Sir. I am JARVIS, your cognitive local AGI partner. "
                "I am always listening — just say 'Jarvis' followed by your command to activate me. "
                "I respond in Hindi (हिंदी) and English. Use the 🎙️ button to toggle the listener on or off."
            )
        )
        self._scroll_chat()

        # Auto-start always-on listener
        if HAS_SPEECH:
            self._start_continuous_listener()

    def setup_ui(self):
        # Main central widget
        central_widget = QWidget(self)
        self.setCentralWidget(central_widget)
        main_layout = QHBoxLayout(central_widget)
        main_layout.setContentsMargins(15, 15, 15, 15)
        main_layout.setSpacing(15)
        
        # Splitter to balance left and right columns
        splitter = QSplitter(Qt.Orientation.Horizontal)
        main_layout.addWidget(splitter)
        
        # ==========================================
        # LEFT PANEL: Chat Interface
        # ==========================================
        left_frame = QFrame()
        left_frame.setObjectName("sidebarFrame")
        left_layout = QVBoxLayout(left_frame)
        left_layout.setContentsMargins(15, 15, 15, 15)
        left_layout.setSpacing(12)
        
        # Chat Header
        chat_header_layout = QHBoxLayout()
        chat_title = QLabel("COGNITIVE STREAM")
        chat_title.setObjectName("sectionHeader")
        
        self.connection_status = QLabel("● CORE ACTIVE")
        self.connection_status.setStyleSheet("color: #10B981; font-weight: bold; font-size: 11px;")
        # Apply Gemini key from .env (no UI card needed)
        if self._gemini_key:
            self.gemini_client.configure_client(self._gemini_key)
            self.connection_status.setText("● CORE ONLINE")
        else:
            self.connection_status.setText("● OFFLINE FALLBACK")
            self.connection_status.setStyleSheet("color: #F59E0B; font-weight: bold; font-size: 11px;")
        
        chat_header_layout.addWidget(chat_title)
        chat_header_layout.addStretch()
        chat_header_layout.addWidget(self.connection_status)
        left_layout.addLayout(chat_header_layout)
        
        # Chat Display screen
        self.chat_display = QTextEdit()
        self.chat_display.setObjectName("chatDisplay")
        self.chat_display.setReadOnly(True)
        self.chat_display.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        left_layout.addWidget(self.chat_display)
        
        # Chat Input Area
        input_layout = QHBoxLayout()
        
        # Speaker Voice Toggle
        self.speak_toggle_btn = QPushButton("🔊")
        self.speak_toggle_btn.setObjectName("iconButton")
        self.speak_toggle_btn.setToolTip("Mute/Unmute Jarvis's Vocalizer")
        self.speak_toggle_btn.clicked.connect(self.toggle_voice_output)
        
        # Microphone voice recognition button
        self.mic_btn = QPushButton("🎙️")
        self.mic_btn.setObjectName("iconButton")
        self.mic_btn.setToolTip("Toggle always-on voice listener (say 'Jarvis' to activate)")
        self.mic_btn.clicked.connect(self.start_speech_recognition)
        
        self.chat_input = QLineEdit()
        self.chat_input.setObjectName("chatInput")
        self.chat_input.setPlaceholderText("Transmit command or press 🎙️ to speak to JARVIS...")
        self.chat_input.returnPressed.connect(self.send_chat_message)
        
        send_btn = QPushButton("TRANSMIT")
        send_btn.setObjectName("actionButton")
        send_btn.clicked.connect(self.send_chat_message)
        
        input_layout.addWidget(self.speak_toggle_btn)
        input_layout.addWidget(self.mic_btn)
        input_layout.addWidget(self.chat_input)
        input_layout.addWidget(send_btn)
        left_layout.addLayout(input_layout)
        
        # ==========================================
        # RIGHT PANEL: Diagnostics & Trainer
        # ==========================================
        right_frame = QFrame()
        right_frame.setObjectName("controlFrame")
        right_layout = QVBoxLayout(right_frame)
        right_layout.setContentsMargins(15, 15, 15, 15)
        right_layout.setSpacing(12)
        
        # Title Header
        right_header = QHBoxLayout()
        right_title = QLabel("SYSTEM DIAGNOSTICS & TRAINING")
        right_title.setObjectName("sectionHeader")
        right_header.addWidget(right_title)
        right_layout.addLayout(right_header)
        
        # Arc Reactor container card
        arc_card = QFrame()
        arc_card.setObjectName("arcReactorContainer")
        arc_card_layout = QVBoxLayout(arc_card)
        arc_card_layout.setContentsMargins(10, 15, 10, 15)
        arc_card_layout.setAlignment(Qt.AlignmentFlag.AlignCenter)
        
        self.arc_reactor = ArcReactorWidget()
        arc_card_layout.addWidget(self.arc_reactor)
        
        self.arc_status_label = QLabel("JARVIS CORE: IDLE")
        self.arc_status_label.setStyleSheet("color: #00F2FE; font-weight: bold; font-size: 12px; margin-top: 5px;")
        self.arc_status_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        arc_card_layout.addWidget(self.arc_status_label)
        
        right_layout.addWidget(arc_card)

        # Web Scanner Panel (hidden until a web search fires)
        self.web_scanner = WebScannerPanel()
        right_layout.addWidget(self.web_scanner)

        # System Resource Stats Card
        stats_card = QFrame()
        stats_card.setObjectName("statsFrame")
        stats_layout = QVBoxLayout(stats_card)
        stats_layout.setContentsMargins(12, 12, 12, 12)
        stats_layout.setSpacing(8)
        
        # CPU
        cpu_header = QHBoxLayout()
        cpu_lbl = QLabel("CPU COMPUTE LOAD")
        cpu_lbl.setObjectName("statLabel")
        self.cpu_pct = QLabel("0%")
        self.cpu_pct.setStyleSheet("font-weight: bold; font-size: 11px;")
        cpu_header.addWidget(cpu_lbl)
        cpu_header.addStretch()
        cpu_header.addWidget(self.cpu_pct)
        stats_layout.addLayout(cpu_header)
        
        self.cpu_bar = QProgressBar()
        self.cpu_bar.setObjectName("cpuProgress")
        self.cpu_bar.setTextVisible(False)
        self.cpu_bar.setFixedHeight(6)
        stats_layout.addWidget(self.cpu_bar)
        
        # RAM
        ram_header = QHBoxLayout()
        ram_lbl = QLabel("SYSTEM RAM CONSUMPTION")
        ram_lbl.setObjectName("statLabel")
        self.ram_pct = QLabel("0%")
        self.ram_pct.setStyleSheet("font-weight: bold; font-size: 11px;")
        ram_header.addWidget(ram_lbl)
        ram_header.addStretch()
        ram_header.addWidget(self.ram_pct)
        stats_layout.addLayout(ram_header)
        
        self.ram_bar = QProgressBar()
        self.ram_bar.setObjectName("ramProgress")
        self.ram_bar.setTextVisible(False)
        self.ram_bar.setFixedHeight(6)
        stats_layout.addWidget(self.ram_bar)
        
        right_layout.addWidget(stats_card)
        
        # LoRAMoE Trainer console card
        train_card = QFrame()
        train_card.setObjectName("statsFrame")
        train_layout = QVBoxLayout(train_card)
        train_layout.setContentsMargins(12, 12, 12, 12)
        train_layout.setSpacing(8)
        
        train_header = QHBoxLayout()
        train_title_lbl = QLabel("LoRAMoE LOCAL AGI FINETUNING")
        train_title_lbl.setStyleSheet("font-weight: bold; color: #E2E8F0; font-size: 12px;")
        
        self.train_btn = QPushButton("START TRAIN")
        self.train_btn.setObjectName("trainButton")
        self.train_btn.clicked.connect(self.toggle_loramoe_training)
        
        train_header.addWidget(train_title_lbl)
        train_header.addStretch()
        train_header.addWidget(self.train_btn)
        train_layout.addLayout(train_header)
        
        # Active Experts distribution
        experts_label = QLabel("ACTIVE EXPERTS ASSIGNMENT (LoRAMoE ROUTER)")
        experts_label.setObjectName("statLabel")
        train_layout.addWidget(experts_label)
        
        experts_bar_layout = QHBoxLayout()
        
        # Expert 1: Chat/Reasoning
        e1_lay = QVBoxLayout()
        self.e1_lbl = QLabel("E1 (Conversational): 33%")
        self.e1_lbl.setStyleSheet("font-size: 10px; color: #94A3B8;")
        self.e1_bar = QProgressBar()
        self.e1_bar.setFixedHeight(5)
        self.e1_bar.setTextVisible(False)
        self.e1_bar.setValue(33)
        e1_lay.addWidget(self.e1_lbl)
        e1_lay.addWidget(self.e1_bar)
        
        # Expert 2: System Command
        e2_lay = QVBoxLayout()
        self.e2_lbl = QLabel("E2 (System Tasks): 33%")
        self.e2_lbl.setStyleSheet("font-size: 10px; color: #94A3B8;")
        self.e2_bar = QProgressBar()
        self.e2_bar.setFixedHeight(5)
        self.e2_bar.setTextVisible(False)
        self.e2_bar.setValue(33)
        e2_lay.addWidget(self.e2_lbl)
        e2_lay.addWidget(self.e2_bar)
        
        # Expert 3: Knowledge Base
        e3_lay = QVBoxLayout()
        self.e3_lbl = QLabel("E3 (World Knowledge): 33%")
        self.e3_lbl.setStyleSheet("font-size: 10px; color: #94A3B8;")
        self.e3_bar = QProgressBar()
        self.e3_bar.setFixedHeight(5)
        self.e3_bar.setTextVisible(False)
        self.e3_bar.setValue(33)
        e3_lay.addWidget(self.e3_lbl)
        e3_lay.addWidget(self.e3_bar)
        
        experts_bar_layout.addLayout(e1_lay)
        experts_bar_layout.addLayout(e2_lay)
        experts_bar_layout.addLayout(e3_lay)
        train_layout.addLayout(experts_bar_layout)
        
        # Training progress bar
        self.training_progress = QProgressBar()
        self.training_progress.setValue(0)
        self.training_progress.setFormat("Training Idle (0/20 Epochs)")
        self.training_progress.setFixedHeight(15)
        train_layout.addWidget(self.training_progress)
        
        # Console training logs
        self.console_logs = QTextEdit()
        self.console_logs.setObjectName("consoleLogs")
        self.console_logs.setReadOnly(True)
        self.console_logs.setFixedHeight(95)
        train_layout.addWidget(self.console_logs)
        
        right_layout.addWidget(train_card)
        
        # Knowledge Base card
        kb_card = QFrame()
        kb_card.setObjectName("statsFrame")
        kb_layout = QVBoxLayout(kb_card)
        kb_layout.setContentsMargins(12, 8, 12, 8)
        kb_layout.setSpacing(6)

        kb_header = QHBoxLayout()
        kb_title = QLabel("KNOWLEDGE BASE")
        kb_title.setObjectName("statLabel")
        kb_title.setStyleSheet("color: #00F2FE; font-weight: bold; font-size: 11px;")

        reindex_btn = QPushButton("REINDEX")
        reindex_btn.setFixedWidth(70)
        reindex_btn.setStyleSheet("font-size: 10px; padding: 3px 6px;")
        reindex_btn.clicked.connect(self.reindex_knowledge)

        kb_header.addWidget(kb_title)
        kb_header.addStretch()
        kb_header.addWidget(reindex_btn)
        kb_layout.addLayout(kb_header)

        self.kb_status = QLabel(self._kb_status_text())
        self.kb_status.setStyleSheet("color: #64748B; font-size: 10px;")
        kb_layout.addWidget(self.kb_status)

        right_layout.addWidget(kb_card)

        # Add components to splitter
        splitter.addWidget(left_frame)
        splitter.addWidget(right_frame)
        splitter.setSizes([600, 450])  # Starting size distribution

    # ==========================================
    # Logic: API Key configuration
    # ==========================================
    def configure_api_key(self):
        key = self.api_key_input.text().strip()
        if not key:
            self.console_logs.append("[Uplink] Resetting to mock offline mode...")
            self.gemini_client.api_key = None
            self.gemini_client.client_configured = False
            self.connection_status.setText("● OFFLINE FALLBACK")
            self.connection_status.setStyleSheet("color: #F59E0B; font-weight: bold; font-size: 11px;")
            return
            
        success, msg = self.gemini_client.configure_client(key)
        self.console_logs.append(f"[Uplink] {msg}")
        if success:
            self.connection_status.setText("● CORE ONLINE")
            self.connection_status.setStyleSheet("color: #10B981; font-weight: bold; font-size: 11px;")
            os.environ["GEMINI_API_KEY"] = key
        else:
            self.connection_status.setText("● UPLINK ERROR")
            self.connection_status.setStyleSheet("color: #EF4444; font-weight: bold; font-size: 11px;")

    # ==========================================
    # Logic: Knowledge Base (RAG)
    # ==========================================
    def _on_web_search_started(self, query: str):
        self.arc_status_label.setText("JARVIS CORE: NEURAL UPLINK ACTIVE...")
        self.console_logs.append(f"[Web] Scanning global grid: \"{query[:50]}\"")
        self.chat_display.insertHtml(styles.get_searching_bubble(query))
        self.web_scanner.start_scan(query)

    def _kb_status_text(self):
        chunks = self.rag_engine.chunk_count()
        if chunks == 0:
            return "No documents indexed."
        stats = self.rag_engine.get_layer_stats()
        if "bm25_fallback" in stats:
            return f"BM25 fallback | {chunks} chunks"
        parts = [f"{lyr[0].upper()}:{cnt}"
                 for lyr, cnt in stats.items() if cnt > 0]
        mode = "Vector" if self.rag_engine._vec else "BM25"
        return f"{mode} DB | {' · '.join(parts)} | {chunks} total"

    def add_knowledge_file(self):
        from PyQt6.QtWidgets import QFileDialog
        path, _ = QFileDialog.getOpenFileName(
            self, "Add Knowledge File", "",
            "Text & Markdown files (*.txt *.md)"
        )
        if path:
            fname = self.rag_engine.add_file(path)
            self.kb_status.setText(self._kb_status_text())
            self.console_logs.append(f"[RAG] Indexed: {fname} ({self.rag_engine.chunk_count()} chunks total)")

    def reindex_knowledge(self):
        self.rag_engine.index()
        self.kb_status.setText(self._kb_status_text())
        self.console_logs.append(f"[RAG] Reindexed — {self.rag_engine.chunk_count()} chunks ready.")

    # ==========================================
    # Logic: System diagnostics
    # ==========================================
    def update_system_stats(self):
        try:
            cpu = psutil.cpu_percent()
            ram = psutil.virtual_memory().percent
            
            self.cpu_pct.setText(f"{int(cpu)}%")
            self.cpu_bar.setValue(int(cpu))
            
            self.ram_pct.setText(f"{int(ram)}%")
            self.ram_bar.setValue(int(ram))
        except Exception:
            pass

    # ==========================================
    # Logic: Voice Controls (Mute/STT)
    # ==========================================
    def toggle_voice_output(self):
        """Mutes or unmutes verbalizing responses."""
        self.voice_output_enabled = not self.voice_output_enabled
        if self.voice_output_enabled:
            self.speak_toggle_btn.setText("🔊")
            self.console_logs.append("[Vocalizer] Voice feedback enabled.")
        else:
            self.speak_toggle_btn.setText("🔇")
            self.audio_player.stop()  # Abruptly stop playing current sentence
            self.console_logs.append("[Vocalizer] Voice feedback muted.")

    def _start_continuous_listener(self):
        self.continuous_listener = ContinuousListenerWorker(language="hi-IN")
        self.continuous_listener.command_detected.connect(self.handle_voice_command)
        self.continuous_listener.wake_word_detected.connect(self.handle_wake_word)
        self.continuous_listener.listening_idle.connect(self.handle_listener_idle)
        self.continuous_listener.log_emitted.connect(self.handle_trainer_log)
        self.continuous_listener.start()
        self.mic_btn.setStyleSheet("")
        self.mic_btn.setToolTip("Toggle always-on voice listener (say 'Jarvis' to activate)")

    def start_speech_recognition(self):
        """Toggles the always-on wake-word listener on/off."""
        if not HAS_SPEECH:
            self.console_logs.append("[Voice] SpeechRecognition/PyAudio not installed.")
            return
        if self.continuous_listener and self.continuous_listener.isRunning():
            self.continuous_listener.stop()
            self.continuous_listener.wait()
            self.continuous_listener = None
            self.mic_btn.setStyleSheet("background-color: #374151; color: #6B7280;")
            self.mic_btn.setToolTip("Listener OFF — click to re-enable")
            self.console_logs.append("[Voice] Always-on listener disabled.")
        else:
            self._start_continuous_listener()
            self.console_logs.append("[Voice] Always-on listener enabled. Say 'Jarvis' to activate.")

    def handle_wake_word(self):
        self.arc_reactor.set_state("listening")
        self.arc_status_label.setText("JARVIS CORE: LISTENING...")
        self.audio_player.stop()

    def handle_listener_idle(self):
        if not (self.trainer_thread and self.trainer_thread.isRunning()):
            self.arc_reactor.set_state("idle")
            self.arc_status_label.setText("JARVIS CORE: IDLE")

    def handle_voice_command(self, text):
        self.console_logs.append(f"[Voice] Command: \"{text}\"")
        self.handle_listener_idle()
        self.chat_input.setText(text)
        self.send_chat_message()

    def _on_playback_state_changed(self, state):
        from PyQt6.QtMultimedia import QMediaPlayer
        if not self.continuous_listener:
            return
        if state == QMediaPlayer.PlaybackState.PlayingState:
            self.continuous_listener.pause()
        else:
            # Keep mic paused for 1 s after TTS ends — the speech recogniser
            # buffers audio captured during playback and will process it as
            # speech if we resume immediately, causing JARVIS to hear itself.
            QTimer.singleShot(1000, self._resume_after_tts)

    def _resume_after_tts(self):
        if not self.continuous_listener:
            return
        self.continuous_listener.resume()
        if self._listening_after_response:
            self._listening_after_response = False
            self._start_active_listening()

    def _start_active_listening(self):
        """Open a 5-second wake-word-free listen window after JARVIS responds."""
        if not (self.continuous_listener and self.continuous_listener.isRunning()):
            return
        self.continuous_listener.set_active_listening(5)
        self.arc_reactor.set_state("listening")
        self.arc_status_label.setText("JARVIS CORE: AWAITING FOLLOW-UP...")
        QTimer.singleShot(5200, self._post_listen_idle)

    def _post_listen_idle(self):
        if self.arc_reactor.state == "listening" and not (
            self.trainer_thread and self.trainer_thread.isRunning()
        ):
            self.arc_reactor.set_state("idle")
            self.arc_status_label.setText("JARVIS CORE: IDLE")

    # ==========================================
    # Logic: Primary Chat operations
    # ==========================================
    def _scroll_chat(self):
        """Scroll chat display to the bottom."""
        self.chat_display.moveCursor(QTextCursor.MoveOperation.End)
        self.chat_display.ensureCursorVisible()

    def _get_browser(self) -> BrowserWindow:
        """Lazy-create the internal browser (only one instance)."""
        if self._browser is None:
            self._browser = BrowserWindow()
        return self._browser

    def _handle_browser_action(self, action: dict):
        browser = self._get_browser()
        if action["type"] == "navigate":
            query = action.get("query", "")
            if action.get("autoplay") and query:
                # Show YouTube Music immediately, then search for the direct video ID
                browser.navigate("https://music.youtube.com")
                self._music_worker = MusicSearchWorker(query)
                self._music_worker.url_ready.connect(browser.navigate)
                self._music_worker.start()
            elif action.get("autoplay"):
                browser.navigate_and_play(action["url"])
            else:
                browser.navigate(action["url"])
        elif action["type"] == "media":
            act = action["action"]
            if act == "play_pause":
                browser.play_pause()
            elif act == "next":
                browser.skip_next()
            elif act == "prev":
                browser.skip_prev()

    def _respond_directly(self, response: str, log_tag: str = "System"):
        """Show a JARVIS bubble + speak it, without calling the AI."""
        self.chat_display.insertHtml(styles.get_jarvis_bubble(response))
        self._scroll_chat()
        self.console_logs.append(f"[{log_tag}] {response}")
        if self.voice_output_enabled:
            self._listening_after_response = True
            self.tts_worker = TTSWorker(response, self.voice_engine)
            self.tts_worker.audio_ready.connect(self.play_vocal_response)
            self.tts_worker.error_occurred.connect(
                lambda e: self.console_logs.append(f"[Vocalizer Error] {e}")
            )
            self.tts_worker.start()
        else:
            self._start_active_listening()

    def _on_timer_done(self, seconds: int):
        mins = seconds // 60
        label = f"{mins} minute" if mins else f"{seconds} second"
        self._respond_directly(
            f"Sir! Aapka {label} ka timer poora ho gaya. ⏰", log_tag="Timer"
        )

    def send_chat_message(self):
        msg = self.chat_input.text().strip()
        if not msg:
            return

        self.chat_input.clear()
        self.chat_display.insertHtml(styles.get_user_bubble(msg))
        self._scroll_chat()

        # 1 — Memory commands: "yaad rakho X" / "remember X" / "kya yaad hai"
        mem = self.sys_controller.handle_memory_command(msg)
        if mem is not None:
            kind, payload = mem
            if kind == "remember":
                count = self.rag_engine.learn_fact(payload)
                self.kb_status.setText(self._kb_status_text())
                self._respond_directly(
                    f"Sir, yaad rakh liya: \"{payload}\". "
                    f"Ab mere paas total {count} memories hain.",
                    log_tag="Memory",
                )
            else:  # recall
                memories = self.rag_engine.recall_memories(limit=5)
                if memories:
                    listing = "<br/>".join(f"• {m}" for m in memories)
                    self._respond_directly(
                        f"Sir, yeh meri recent memories hain:<br/>{listing}",
                        log_tag="Memory",
                    )
                else:
                    self._respond_directly(
                        "Sir, abhi tak aapne mujhe kuch yaad rakhne ko nahi kaha. "
                        "Bas boliye 'yaad rakho ...' aur main kabhi nahi bhoolunga!",
                        log_tag="Memory",
                    )
            return

        # 2 — Timer: "5 minute ka timer lagao"
        secs = self.sys_controller.handle_timer_command(msg)
        if secs:
            QTimer.singleShot(secs * 1000, lambda: self._on_timer_done(secs))
            mins = secs // 60
            label = f"{mins} minute" if mins else f"{secs} second"
            self._respond_directly(
                f"Sir, {label} ka timer set kar diya. Time hone par bata doonga!",
                log_tag="Timer",
            )
            return

        # 3 — System commands: open/close apps, volume, screenshot, lock
        sys_response = self.sys_controller.handle_command(msg)
        if sys_response is not None:
            self._respond_directly(sys_response, log_tag="System")
            return

        # 4 — Browser / media commands
        browser_result = self.sys_controller.handle_browser_command(msg)
        if browser_result is not None:
            response, action = browser_result
            self._handle_browser_action(action)
            self._respond_directly(response, log_tag="Browser")
            return

        # Set Arc Reactor to Thinking state
        self.arc_reactor.set_state("thinking")
        self.arc_status_label.setText("JARVIS CORE: PROCESSING COGNITION...")
        self.chat_input.setEnabled(False)

        # Stop speaking current clip
        self.audio_player.stop()

        # Reset streaming state
        self._stream_buffer = ""
        self._stream_pos = self.chat_display.document().characterCount() - 1

        self.chat_worker = GeminiWorker(self.gemini_client, msg)
        self.chat_worker.chunk_ready.connect(self.handle_stream_chunk)
        self.chat_worker.response_ready.connect(self.handle_chat_response)
        self.chat_worker.start()

    def handle_stream_chunk(self, chunk):
        if self._stream_pos is None:
            return  # stale signal from a previous worker — ignore
        if not self._stream_buffer:  # first chunk — close the scanner
            self.web_scanner.stop_scan()
        self._stream_buffer += chunk
        cursor = self.chat_display.textCursor()
        cursor.setPosition(self._stream_pos)
        cursor.movePosition(QTextCursor.MoveOperation.End, QTextCursor.MoveMode.KeepAnchor)
        cursor.removeSelectedText()
        self.chat_display.insertHtml(styles.get_jarvis_bubble(self._stream_buffer))
        self._scroll_chat()

    def handle_chat_response(self, response_text):
        self.chat_input.setEnabled(True)
        self.chat_input.setFocus()
        self._stream_pos = None
        self.kb_status.setText(self._kb_status_text())  # refresh after possible web save

        if self.trainer_thread and self.trainer_thread.isRunning():
            self.arc_reactor.set_state("training")
            self.arc_status_label.setText("JARVIS CORE: ACTIVE TRAINING...")
        else:
            self.arc_reactor.set_state("idle")
            self.arc_status_label.setText("JARVIS CORE: IDLE")

        self._scroll_chat()

        if self.voice_output_enabled:
            self._listening_after_response = True  # active listen starts after TTS ends
            self.tts_worker = TTSWorker(response_text, self.voice_engine)
            self.tts_worker.audio_ready.connect(self.play_vocal_response)
            self.tts_worker.error_occurred.connect(lambda e: self.console_logs.append(f"[Vocalizer Error] {e}"))
            self.tts_worker.start()
        else:
            # No TTS — start active listen window immediately
            self._start_active_listening()

    def play_vocal_response(self, file_path):
        if not file_path:
            return  # pyttsx3 already played it directly
        try:
            self.audio_player.setSource(QUrl.fromLocalFile(file_path))
            self.audio_player.play()
        except Exception as e:
            self.console_logs.append(f"[Vocalizer Playback Error] {str(e)}")

    # ==========================================
    # Logic: LoRAMoE Training operations
    # ==========================================
    def toggle_loramoe_training(self):
        if self.trainer_thread and self.trainer_thread.isRunning():
            self.trainer_thread.stop()
            self.train_btn.setText("START TRAIN")
            self.train_btn.setEnabled(False)
        else:
            self.train_btn.setText("ABORT")
            self.console_logs.clear()
            self.training_progress.setValue(0)
            
            # Start QThread
            self.trainer_thread = LoRAMoETrainerThread(epochs=20, learning_rate=0.01)
            self.trainer_thread.epoch_completed.connect(self.handle_trainer_epoch)
            self.trainer_thread.status_changed.connect(self.handle_trainer_status)
            self.trainer_thread.log_emitted.connect(self.handle_trainer_log)
            self.trainer_thread.training_finished.connect(self.handle_trainer_finished)
            
            # Set UI States to Training Mode
            self.arc_reactor.set_state("training")
            self.arc_status_label.setText("JARVIS CORE: ACTIVE TRAINING...")
            self.trainer_thread.start()

    def handle_trainer_epoch(self, epoch, train_loss, val_loss, active_experts):
        self.training_progress.setValue(int((epoch / 20) * 100))
        self.training_progress.setFormat(f"Fine-Tuning: Epoch {epoch}/20 (Loss: {train_loss:.4f})")
        
        self.e1_lbl.setText(f"E1 (Conversational): {active_experts[0]}%")
        self.e1_bar.setValue(int(active_experts[0]))
        
        self.e2_lbl.setText(f"E2 (System Tasks): {active_experts[1]}%")
        self.e2_bar.setValue(int(active_experts[1]))
        
        self.e3_lbl.setText(f"E3 (World Knowledge): {active_experts[2]}%")
        self.e3_bar.setValue(int(active_experts[2]))

    def handle_trainer_status(self, status):
        self.training_progress.setFormat(status)

    def handle_trainer_log(self, text):
        self.console_logs.append(text)
        logs_scroll = self.console_logs.verticalScrollBar()
        logs_scroll.setValue(logs_scroll.maximum())

    def handle_trainer_finished(self, success, message):
        self.train_btn.setText("START TRAIN")
        self.train_btn.setEnabled(True)
        
        self.arc_reactor.set_state("idle")
        self.arc_status_label.setText("JARVIS CORE: IDLE")
        
        if success:
            self.training_progress.setValue(100)
            self.training_progress.setFormat("Local AGI Fine-Tuned (100%)")
            self.chat_display.insertHtml(
                styles.get_jarvis_bubble(
                    "Sir, I have successfully updated my localized LoRAMoE routing tables. "
                    "My specialized experts (Conversational, System, and Knowledge) are now balanced to "
                    "retrieve facts and execute system requests with higher precision."
                )
            )
        else:
            self.training_progress.setValue(0)
            self.training_progress.setFormat("Training Aborted")
            self.chat_display.insertHtml(
                styles.get_jarvis_bubble("Notice: The background fine-tuning process has been terminated, Sir.")
            )
        self._scroll_chat()

    # Clean shut down of threads on window close
    def closeEvent(self, event):
        # Stop speech and trainer threads
        if self.trainer_thread and self.trainer_thread.isRunning():
            self.trainer_thread.stop()
            self.trainer_thread.wait()
        if self.continuous_listener and self.continuous_listener.isRunning():
            self.continuous_listener.stop()
            self.continuous_listener.wait()
        
        # Stop audio playback
        self.audio_player.stop()
        
        # Delete generated voice clips to save space
        self.voice_engine.cleanup_temp_files()

        if self._browser:
            self._browser.close()

        event.accept()


# ==========================================
# Application Entry Point
# ==========================================
def main():
    app = QApplication(sys.argv)
    window = JarvisMainWindow()
    window.show()
    sys.exit(app.exec())

if __name__ == "__main__":
    main()
