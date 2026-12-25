import os
import re
import asyncio
import tempfile
import glob


class VoiceEngine:
    def __init__(self, temp_dir=None):
        self.temp_dir = temp_dir or os.path.join(os.path.dirname(os.path.abspath(__file__)), "temp_audio")
        os.makedirs(self.temp_dir, exist_ok=True)
        # Indian English neural voice — handles Hinglish naturally
        self.edge_voice = "en-IN-NeerjaNeural"
        self.cleanup_temp_files()

    def contains_hindi(self, text: str) -> bool:
        return any('ऀ' <= c <= 'ॿ' for c in text)

    def clean_text_for_speech(self, text: str) -> str:
        text = re.sub(r'[*•\-]', ' ', text)
        text = re.sub(r'\[(.*?)\]\(.*?\)', r'\1', text)
        text = re.sub(r'\s+', ' ', text).strip()
        return text

    def speak_local(self, text: str) -> bool:
        """
        Primary TTS: edge-tts with Indian neural voice (natural, handles Hinglish).
        Saves to temp MP3 and returns path via audio_ready signal path.
        Returns the file path on success, or None on failure.
        """
        cleaned = self.clean_text_for_speech(text)
        if not cleaned:
            return None
        try:
            import edge_tts
            voice = "hi-IN-SwaraNeural" if self.contains_hindi(cleaned) else self.edge_voice
            tmp = tempfile.NamedTemporaryFile(dir=self.temp_dir, delete=False, suffix=".mp3")
            tmp.close()

            async def _generate():
                communicate = edge_tts.Communicate(cleaned, voice)
                await communicate.save(tmp.name)

            asyncio.run(_generate())
            return tmp.name
        except Exception as e:
            print(f"[VoiceEngine] edge-tts failed: {e}")
            return None

    def generate_speech(self, text: str) -> str:
        """Fallback TTS via gTTS (requires internet, robotic but reliable)."""
        try:
            from gtts import gTTS
            cleaned = self.clean_text_for_speech(text)
            if not cleaned:
                return None
            lang = 'hi' if self.contains_hindi(cleaned) else 'en'
            tld = 'com' if lang == 'hi' else 'co.uk'
            tts = gTTS(text=cleaned, lang=lang, tld=tld, slow=False)
            tmp = tempfile.NamedTemporaryFile(dir=self.temp_dir, delete=False, suffix=".mp3")
            tmp.close()
            tts.save(tmp.name)
            return tmp.name
        except Exception as e:
            print(f"[VoiceEngine] gTTS failed: {e}")
            return None

    def cleanup_temp_files(self):
        try:
            for f in glob.glob(os.path.join(self.temp_dir, "*.mp3")):
                try:
                    os.remove(f)
                except Exception:
                    pass
        except Exception:
            pass
