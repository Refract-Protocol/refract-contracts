import subprocess
import sys
from pathlib import Path

SCRIPT = Path(__file__).with_name("check_soroban_footguns.py")


def test_unparseable_file_exits_nonzero(tmp_path):
    broken = tmp_path / "broken.rs"
    broken.write_bytes(b"\xff\xfe\x00\x00")

    result = subprocess.run(
        [sys.executable, str(SCRIPT), str(broken)],
        capture_output=True,
        text=True,
    )

    assert result.returncode != 0
    assert str(broken) in result.stderr


def test_clean_file_exits_zero(tmp_path):
    clean = tmp_path / "clean.rs"
    clean.write_text("pub fn ok() -> u32 { 1 }\n", encoding="utf-8")

    result = subprocess.run(
        [sys.executable, str(SCRIPT), str(clean)],
        capture_output=True,
        text=True,
    )

    assert result.returncode == 0
