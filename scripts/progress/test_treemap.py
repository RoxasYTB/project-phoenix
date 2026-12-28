import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from treemap import FEATURE_STATE, read_parity_page


def test_every_checked_row_counts_as_done(tmp_path):
    page = tmp_path / "zone.md"
    page.write_text(
        "| a | ✅ |\n"
        "| b | ✅ measured 2026-12-02: rail 72 |\n"
        "| c | ✅ from CSS |\n"
        "| d | ⚠ close |\n"
        "| e | ❌ missing icon |\n"
        "| f | ➖ not applicable |\n"
        "| g | no mark |\n",
        encoding="utf-8",
    )
    assert read_parity_page(page) == ["verified", "verified", "verified", "partial", "broken", "missing"]


def test_the_last_marked_cell_wins(tmp_path):
    page = tmp_path / "zone.md"
    page.write_text("| ✅ old | ⚠ still off by a lot |\n", encoding="utf-8")
    assert read_parity_page(page) == ["partial"]


def test_feature_states():
    assert FEATURE_STATE["verified for real"] == "verified"
    assert FEATURE_STATE["verified"] == "verified"
    assert FEATURE_STATE["present, not verified"] == "coded"
    assert FEATURE_STATE["known broken"] == "broken"
    assert FEATURE_STATE["missing"] == "missing"


if __name__ == "__main__":
    import tempfile

    with tempfile.TemporaryDirectory() as d:
        test_every_checked_row_counts_as_done(Path(d))
        test_the_last_marked_cell_wins(Path(d))
    test_feature_states()
