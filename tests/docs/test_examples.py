"""Running examples (feature 027)."""

import time
from concurrent.futures import ThreadPoolExecutor

from fairyflow_docs import cache, examples


def test_equal_examples_running_at_once_are_rendered_once(docs_root, monkeypatch):
    rendered = []

    def run(kind, source, options, key):
        rendered.append(key)
        cache.new_result_dir(key)
        time.sleep(0.2)
        cache.store_result(key, {"stills": []})

    monkeypatch.setattr(examples, "run", run)
    with ThreadPoolExecutor(max_workers=2) as pool:
        outcomes = list(pool.map(lambda _: examples.prepare_one("slide", "Rect()", {}), range(2)))
    assert sorted(outcome.status for outcome in outcomes) == ["reused", "run"]
    assert len(rendered) == 1
