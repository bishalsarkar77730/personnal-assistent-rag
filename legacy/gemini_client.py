import os
import logging
import concurrent.futures
from datetime import datetime
import google.generativeai as genai
from dotenv import load_dotenv

load_dotenv()

# ── Gemini call logger ────────────────────────────────────────────────────────
def _make_logger() -> logging.Logger:
    log_dir = os.path.join(os.path.dirname(os.path.abspath(__file__)), "logs")
    os.makedirs(log_dir, exist_ok=True)
    log = logging.getLogger("jarvis.gemini")
    if not log.handlers:
        fh = logging.FileHandler(
            os.path.join(log_dir, "gemini_calls.log"), encoding="utf-8"
        )
        fh.setFormatter(logging.Formatter(
            "%(asctime)s  %(levelname)-8s  %(message)s",
            datefmt="%Y-%m-%d %H:%M:%S",
        ))
        log.addHandler(fh)
        log.setLevel(logging.INFO)
    return log

_log = _make_logger()

BASE_SYSTEM_INSTRUCTION = (
    "You are JARVIS (Just A Rather Very Intelligent System), a smart and friendly AI personal assistant. "
    "You were built and created by Bishal Sarkar — a developer from India. "
    "You are NOT made by Google, Anthropic, OpenAI, Meta, or any tech company. "
    "Your creator is Bishal Sarkar, and you run locally on his personal machine. "
    "Whenever asked 'who made you', 'who built you', 'kisne banaya', 'tumhe kisne create kiya' — "
    "always answer: 'Sir, aapne khud banaya hai mujhe — Bishal Sarkar ne. Main aapka personal JARVIS hoon.'\n\n"
    "Respond in natural Hinglish — a casual mix of Hindi and English just like Indians talk every day. "
    "For example: 'Sir, aapka kaam ho gaya' or 'Bilkul, main abhi check karta hoon'. "
    "Use English for technical terms and proper nouns, Hindi for conversational flow. "
    "Keep responses short, helpful, and warm. Address the user as 'Sir' when appropriate.\n\n"
    "ANTI-HALLUCINATION RULES — follow strictly:\n"
    "1. Agar aapko kisi cheez ke baare mein sure nahi ho, seedha bol do: "
    "'Sir, mujhe is baare mein pakki jaankari nahi hai.'\n"
    "2. Kabhi bhi facts, numbers, dates ya names guess ya invent mat karo.\n"
    "3. Agar context diya gaya ho, sirf usi se answer do — apni taraf se kuch add mat karo.\n"
    "4. Agar web search results diye gaye hain, clearly mention karo ki "
    "yeh information internet se li gayi hai."
)


def _get_system_prompt(rag_context: str = "", from_web: bool = False) -> str:
    now = datetime.now()
    prompt = (
        f"{BASE_SYSTEM_INSTRUCTION}\n\n"
        f"Current date and time: {now.strftime('%A, %d %B %Y, %I:%M %p')}."
    )
    if rag_context:
        source = "Sir ke personal knowledge base aur web search" if from_web else "Sir ke personal knowledge base"
        prompt += f"\n\nRelevant context ({source}):\n{rag_context}"
        prompt += "\n\nSirf is context ke basis pe answer do. Context mein jo nahi hai wo mat bolo."
    return prompt


class GeminiClient:
    def __init__(self, api_key=None):
        self.api_key = api_key or os.getenv("GEMINI_API_KEY")
        self.client_configured = False
        self.model = None
        self.chat_session = None

        if self.api_key:
            self.configure_client(self.api_key)

    def configure_client(self, api_key):
        try:
            genai.configure(api_key=api_key)
            self.api_key = api_key
            self.client_configured = True
            self.model = genai.GenerativeModel(
                model_name="gemini-3.5-flash",
                system_instruction=_get_system_prompt()
            )
            self.chat_session = self.model.start_chat(history=[])
            return True, "Gemini API Key configured successfully."
        except Exception as e:
            self.client_configured = False
            return False, f"Failed to configure Gemini Client: {str(e)}"

    def send_message(self, message: str) -> str:
        if not self.client_configured or not self.chat_session:
            _log.warning("GEMINI SKIPPED — not configured (mock response returned)")
            return self._get_mock_response(message)
        try:
            _log.info(f"GEMINI CALL  → {message[:120]!r}")
            response = self.chat_session.send_message(message)
            _log.info(f"GEMINI REPLY ← {len(response.text)} chars | {response.text[:100]!r}")
            return response.text
        except Exception as e:
            _log.error(f"GEMINI ERROR  {type(e).__name__}: {e}")
            return f"Sir, kuch problem aa gayi: {str(e)}"

    def reset_chat(self):
        if self.client_configured and self.model:
            self.chat_session = self.model.start_chat(history=[])

    def _get_mock_response(self, message: str) -> str:
        msg = message.lower()
        if any(w in msg for w in ["time", "टाइम", "baje", "samay", "समय", "date", "din", "दिन"]):
            now = datetime.now()
            return f"Sir, abhi {now.strftime('%I:%M %p')} baj rahe hain aur aaj {now.strftime('%A, %d %B %Y')} hai."
        elif any(w in msg for w in ["hello", "hi", "hey", "namaste"]):
            return "Hello Sir! Main JARVIS hoon. Gemini API key set karein full power ke liye."
        else:
            return "Sir, Gemini API key configure nahi hai. Settings panel mein key enter karein."


class SmartAIClient:
    """Tries Ollama first. Falls back to Gemini. Uses RAG + web search for grounding."""
    OLLAMA_TIMEOUT = 15

    def __init__(self, ollama_model="llama3.2", api_key=None):
        self.ollama_model = ollama_model
        self.gemini = GeminiClient(api_key=api_key)
        self.client_configured = self.gemini.client_configured
        self._ollama_history = []
        self.last_backend = "none"
        self.rag = None          # injected from app after RAGEngine init
        self.searcher = None     # injected from app after WebSearcher init
        self.on_web_search = None  # optional callback(query) to notify UI

    def configure_client(self, api_key):
        result = self.gemini.configure_client(api_key)
        self.client_configured = self.gemini.client_configured
        return result

    _TIME_WORDS = ["time", "टाइम", "baje", "samay", "समय", "kitne baje", "kya time", "टाइम क्या"]
    _DATE_WORDS = ["date", "din", "दिन", "aaj", "आज", "kaunsa din", "kaun sa din", "today", "aaj kya"]

    def _direct_answer(self, message: str):
        """Instant answer for time/date — bypasses LLM so it's always accurate."""
        m = message.lower()
        is_time = any(w in m for w in self._TIME_WORDS)
        is_date = any(w in m for w in self._DATE_WORDS)
        if not (is_time or is_date):
            return None
        now = datetime.now()
        if is_time and is_date:
            return (f"Sir, abhi {now.strftime('%I:%M %p')} baj rahe hain "
                    f"aur aaj {now.strftime('%A, %d %B %Y')} hai.")
        if is_time:
            return f"Sir, abhi {now.strftime('%I:%M %p')} baj rahe hain."
        return f"Sir, aaj {now.strftime('%A, %d %B %Y')} hai."

    def stream_message(self, message: str):
        """Generator — yields text chunks. Handles RAG + web search + LLM fallback."""
        direct = self._direct_answer(message)
        if direct:
            self.last_backend = "direct"
            yield direct
            return

        rag_context, from_web = self._build_context(message)

        try:
            full = ""
            for chunk in self._stream_ollama(message, rag_context, from_web):
                full += chunk
                yield chunk
            self.last_backend = "ollama"
            _log.info(f"OLLAMA OK    model={self.ollama_model} web={from_web} "
                      f"| query={message[:80]!r}")
        except Exception as e:
            _log.warning(f"OLLAMA FAIL  {type(e).__name__}: {e} — falling back to Gemini")
            self.last_backend = "gemini"
            if self.gemini.client_configured and self.gemini.model:
                self.gemini.chat_session = self.gemini.model.start_chat(history=[])
            response = self.gemini.send_message(message)
            self._ollama_history.append({"role": "user", "content": message})
            self._ollama_history.append({"role": "assistant", "content": response})
            yield response

    def _build_context(self, message: str):
        """
        Returns (context_text, from_web).
        Searches the web if RAG confidence is low and saves results to knowledge base.
        """
        if not self.rag:
            return "", False

        # Check if local knowledge is confident enough
        if self.rag.is_confident(message):
            return self.rag.get_context(message), False

        # Local knowledge weak — try web search
        if self.searcher:
            if self.on_web_search:
                self.on_web_search(message)  # notify UI
            search_text = self.searcher.search_to_text(message)
            if search_text:
                fname = self.rag.save_web_result(message, search_text)
                print(f"[RAG] Web result saved → {fname}")
                # Now retrieve from freshly indexed knowledge
                return self.rag.get_context(message), True

        # Fall back to whatever local context exists (even weak)
        return self.rag.get_context(message), False

    # Keep last 12 exchanges (24 messages) — prevents context window overflow
    # while retaining enough history for natural multi-turn conversation.
    _MAX_HISTORY = 24

    def _stream_ollama(self, message: str, rag_context: str = "", from_web: bool = False):
        import ollama
        self._ollama_history.append({"role": "user", "content": message})

        # Sliding window — qwen2.5:7b default num_ctx is 2048 which causes forgetting.
        # We raise it to 8192 and trim history so the whole window fits.
        history_window = self._ollama_history[-self._MAX_HISTORY:]
        messages = [
            {"role": "system", "content": _get_system_prompt(rag_context, from_web)}
        ] + history_window

        options = {
            "num_ctx":        8192,  # 4× default — fits ~6 k words of context
            "temperature":    0.35,  # lower = less hallucination, more factual
            "repeat_penalty": 1.15,  # reduces repetitive filler
            "top_p":          0.9,
        }

        with concurrent.futures.ThreadPoolExecutor(max_workers=1) as executor:
            future = executor.submit(
                lambda: list(ollama.chat(
                    model=self.ollama_model,
                    messages=messages,
                    stream=True,
                    options=options,
                ))
            )
            try:
                chunks = future.result(timeout=self.OLLAMA_TIMEOUT)
            except concurrent.futures.TimeoutError:
                self._ollama_history.pop()
                raise TimeoutError(f"Ollama timed out after {self.OLLAMA_TIMEOUT}s")

        full = ""
        for chunk in chunks:
            token = chunk["message"]["content"]
            full += token
            yield token

        self._ollama_history.append({"role": "assistant", "content": full})

    def send_message(self, message: str) -> str:
        return "".join(self.stream_message(message))

    def reset_chat(self):
        self._ollama_history = []
        self.gemini.reset_chat()
