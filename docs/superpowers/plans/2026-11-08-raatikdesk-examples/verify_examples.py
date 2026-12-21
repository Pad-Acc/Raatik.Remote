"""Validate documentation fixtures only: no network or installer execution."""
from pathlib import Path
from datetime import datetime
import hashlib
import json
import math
import uuid

ROOT = Path(__file__).resolve().parent

def read(name):
    return json.loads((ROOT / name).read_text(encoding="utf-8"))

def epoch(value):
    return int(datetime.fromisoformat(value.replace("Z", "+00:00")).timestamp() * 1000)

def normalize(value):
    value = value.translate(str.maketrans("۰۱۲۳۴۵۶۷۸۹٠١٢٣٤٥٦٧٨٩", "01234567890123456789"))
    value = value.replace("ي", "ی").replace("ى", "ی").replace("ك", "ک").strip().lower()
    return value.replace(" ", "") if value.replace(" ", "").isdigit() else value

def main():
    history = read("history-fixtures.json")
    update = read("update-fixtures.json")
    acceptance = read("acceptance-cases.json")
    ids = set()
    for row in history["records"]:
        assert str(uuid.UUID(row["record_id"])) == row["record_id"]
        assert row["record_id"] not in ids
        ids.add(row["record_id"])
        assert row["schema"] == 1 and row["elapsed_ms"] >= 0
        assert len(row["note"]) <= 2000 and row["note_revision"] >= 0
        if row["status"] != "completed":
            assert row["ended_at_utc_ms"] is None
    for case in history["queries"]:
        q = case["input"]
        rows = [r for r in history["records"]
                if (q["from_utc_ms"] is None or r["started_at_utc_ms"] >= q["from_utc_ms"])
                and (q["to_utc_ms"] is None or r["started_at_utc_ms"] < q["to_utc_ms"])
                and (normalize(q["search"]) in normalize(r["peer_id"])
                     or normalize(q["search"]) in normalize(r["peer_name"]))]
        rows.sort(key=lambda r: (-r["started_at_utc_ms"], r["record_id"]))
        assert len(rows) == case["expected_total"], case["id"]
        assert [r["record_id"] for r in rows[q["offset"]:q["offset"] + q["limit"]]] == case["expected_ids"]
    today = history["date_cases"][0]
    assert epoch(today["from_utc"]) == history["queries"][0]["input"]["from_utc_ms"]
    for case in history["duration_cases"]:
        sec = case["elapsed_ms"] // 1000
        value = f"{sec // 3600:02d}:{sec // 60 % 60:02d}:{sec % 60:02d}"
        if case["status"] == "interrupted":
            value = "حداقل " + value
        assert value == case["expected"]
    notes = {row["record_id"]: (row["note"], row["note_revision"]) for row in history["records"]}
    for step in history["note_steps"]:
        old_note, revision = notes[step["record_id"]]
        if step.get("error") == "note_conflict":
            assert step["expected_revision"] != revision
        else:
            assert step["expected_revision"] == revision
            new_revision = revision + (step["note"] != old_note)
            assert new_revision == step["result_revision"]
            notes[step["record_id"]] = (step["note"], new_revision)
    blob = update["artifact_utf8"].encode("utf-8")
    metadata = update["metadata"]
    assert len(blob) == metadata["sizeBytes"]
    assert hashlib.sha256(blob).hexdigest() == metadata["sha256"]
    assert "fixture-not-valid" in metadata["downloadUrl"]
    assert metadata["appId"] == "RaatikDesk" and metadata["schema"] == 1
    for case in update["version_cases"]:
        current = tuple(map(int, case["current"].split(".")))
        latest = tuple(map(int, case["latest"].split(".")))
        assert (latest > current) == case["newer"]
    assert {s["state"] for s in update["states"]} == {
        "idle", "checking", "current", "available", "downloading", "ready", "blocked", "applying", "error"
    }
    for snapshot in update["states"]:
        assert set(snapshot) == {"state", "metadata", "receivedBytes", "installToken", "errorCode", "installationKind"}
        if snapshot["state"] not in {"ready", "blocked"}:
            assert snapshot["installToken"] is None
    assert len(acceptance["visual"]) == 32 and len(acceptance["functional"]) == 20
    cases = acceptance["visual"] + acceptance["functional"]
    assert len({c["id"] for c in cases}) == len(cases)
    assert all(c["status"] == "not-run" and c["evidence"] is None for c in cases)
    for case in acceptance["geometry"]:
        vw, vh = case["viewport"]
        rw, rh = case["remote"]
        scale = min(vw / rw, vh / rh)
        assert math.isclose(scale, case["scale"], abs_tol=1e-9)
        assert math.isclose((vw - rw * scale) / 2, case["offset"][0], abs_tol=1e-9)
        assert math.isclose((vh - rh * scale) / 2, case["offset"][1], abs_tol=1e-9)
    print("PASS: 3 fixture files; 32 native visual cases; 20 functional cases; examples only.")

if __name__ == "__main__":
    main()
