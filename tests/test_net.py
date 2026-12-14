"""How the program introduces itself to the servers it asks."""
import re
import urllib.request
from pathlib import Path

import gpxfilm
from gpxfilm import net, osm, task

ROOT = Path(__file__).resolve().parent.parent


def test_every_request_names_the_program_its_version_and_the_project(monkeypatch):
    sent = []

    class Answer:
        def __enter__(self):
            return self

        def __exit__(self, *exc):
            return False

        def read(self):
            return b"ok"

    def urlopen(req, timeout=None, context=None):
        sent.append(req)
        return Answer()

    monkeypatch.setattr(urllib.request, "urlopen", urlopen)
    assert net.http_get("https://example.org/tile.png") == b"ok"
    assert net.http_get("https://example.org/api", data=b"q=1") == b"ok"                 # a query sent as a form
    ua = f"gpxfilm/{gpxfilm.__version__} (+https://github.com/TomaszBojanowski/gpxfilm)"
    assert [r.get_header("User-agent") for r in sent] == [ua, ua]


def test_every_download_goes_through_http_get():
    """No other module opens a connection of its own, so none can leave the User-Agent out."""
    for f in sorted((ROOT / "gpxfilm").glob("*.py")):
        if f.name != "net.py":
            assert not re.search(r"urlopen|HTTPS?Connection|urllib3|\brequests\b|socket\.create_connection", f.read_text(encoding="utf-8")), f.name


def test_a_source_tree_never_built_has_a_version_too():
    assert re.fullmatch(r"\d+(\.\d+)*((a|b|rc|\.dev|\.post)\d+)*(\+[\w.]+)?", gpxfilm.__version__), gpxfilm.__version__


def test_an_error_page_with_status_200_sends_the_query_to_the_next_server(monkeypatch, tmp_path):
    """A broken Overpass server answers 200 with an HTML page: the next server is asked at once, and the log says why."""
    asked, said = [], []

    def http_get(url, **kw):
        asked.append(url)
        return b"<html><body>Error: runtime error: open64: 2 No such file or directory</body></html>" if len(asked) == 1 else b'{"elements": [{"id": 1}]}'

    monkeypatch.setattr(osm, "http_get", http_get)
    monkeypatch.setattr(osm, "CACHE", tmp_path)
    with task.running(task.Task(lambda event: said.append(event.text) if isinstance(event, task.Message) else None)):
        assert osm.overpass("query", "asking {server}") == {"elements": [{"id": 1}]}
    assert asked == list(osm.SERVERS[:2])
    assert said[1].strip() == "nie udało się: serwer przysłał stronę z opisem błędu zamiast danych"


def test_an_answer_the_server_gave_up_on_is_not_kept(monkeypatch, tmp_path):
    """Overpass reports a query it could not finish as valid JSON with no elements and a remark: the next server is asked, and
    only its answer goes to the cache. An empty answer without a remark is a result like any other."""
    asked, said = [], []
    gave_up = b'{"elements": [], "remark": "runtime error: Query timed out in \\"query\\" at line 1 after 63 seconds."}'

    def http_get(url, **kw):
        asked.append(url)
        return gave_up if len(asked) == 1 else b'{"elements": []}'

    monkeypatch.setattr(osm, "http_get", http_get)
    monkeypatch.setattr(osm, "CACHE", tmp_path)
    with task.running(task.Task(lambda event: said.append(event.text) if isinstance(event, task.Message) else None)):
        assert osm.overpass("query", "asking {server}") == {"elements": []}
    assert asked == list(osm.SERVERS[:2])
    assert "Query timed out" in said[1]
    assert [p.read_text() for p in (tmp_path / "osm").iterdir()] == ['{"elements": []}']
