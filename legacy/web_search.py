import re
from datetime import datetime


class WebSearcher:
    """DuckDuckGo search — no API key needed, completely free."""

    def search(self, query: str, max_results: int = 4) -> list:
        try:
            from ddgs import DDGS
        except ImportError:
            from duckduckgo_search import DDGS
        try:
            with DDGS() as ddgs:
                return list(ddgs.text(query, max_results=max_results))
        except Exception as e:
            print(f"[WebSearch] Search failed: {e}")
            return []

    def search_to_text(self, query: str, max_results: int = 4) -> str:
        results = self.search(query, max_results)
        if not results:
            return ""
        lines = [f"Web Search Results for: {query}\nSearched on: {datetime.now().strftime('%d %B %Y, %I:%M %p')}\n"]
        for i, r in enumerate(results, 1):
            lines.append(f"--- Result {i} ---")
            lines.append(f"Title: {r.get('title', '')}")
            lines.append(f"Source: {r.get('href', '')}")
            lines.append(r.get('body', ''))
            lines.append("")
        return "\n".join(lines)

    def make_filename(self, query: str) -> str:
        safe = re.sub(r'[^\w\s-]', '', query)[:40].strip().replace(' ', '_')
        ts = datetime.now().strftime('%Y%m%d_%H%M%S')
        return f"web_{safe}_{ts}.txt"
