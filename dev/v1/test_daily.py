"""Result contracts at the controller, including valid hashes for bad results."""
import copy
from hashlib import sha256
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "examples"))
import daily


class ResultTests(unittest.TestCase):
    def test_observed_recovery_and_storage_ignore_gaps(self):
        with tempfile.TemporaryDirectory() as temp:
            journal = Path(temp)
            daily.record(journal, "intervention", dict(intervention="route", recovery_ms=1250))
            daily.record(journal, "manual", dict(intervention="approval"))
            daily.record(journal, "duplicate", dict(incident="duplicate-execution"))
            for sample_ms, size, complete in [(1, 14, True), (2, 15, True), (3, 800, False)]:
                daily.record(journal, str(sample_ms), dict(sample_ms=sample_ms, bytes=size,
                                                          allocated_bytes=4096, complete=complete))
            summary = daily.summary(journal)
            self.assertEqual(summary["total_recovery_ms"], 1250)
            self.assertEqual(summary["observed_recoveries"], 1)
            self.assertEqual(summary["reported_incidents"], {"duplicate-execution": 1})
            self.assertEqual(summary["storage"], dict(complete_samples=2, incomplete_samples=1,
                                                       bytes_change=1, allocated_bytes_change=0))
            self.assertFalse(summary["observed_runs"])

    def test_minimum_must_hold_per_worker(self):
        # A correct digest attests to these bytes even if their claim is wrong.
        digest = sha256((daily.HERE / "ci.sh").read_bytes()).hexdigest()
        plan = dict(id="case", mission="ci", stages=[])
        state = dict(spec=plan, state="succeeded", stages={}, created_ms=1, updated_ms=3)
        files = {}
        for key, count in [("host", 10), ("worker", 1)]:
            raw = json.dumps(dict(suite="cargo", passed=True, os="linux", arch="x86_64",
                                  tests_passed=count))
            item = dict(name="ci.json", size=len(raw), digest=sha256(raw.encode()).hexdigest())
            files[key] = dict(content=raw, digest=item["digest"])
            target = dict(device=key, grant="ci")
            spec = dict(id=key, targets=[target], max_attempts=1, digest=digest,
                        args=["cargo"], requires={"snapshot": "sample", "os": "linux"})
            plan["stages"].append(spec)
            receipt = dict(**target, args=["cargo"], exit_code=0, verified=True, state="succeeded",
                           task=key, program_digest=digest, program_snapshot="sample", artifacts=[item])
            state["stages"][key] = dict(attempts=[dict(id=key, receipt=receipt)])

        def response(op, run, *args):
            return state if op == "status" else files[args[0]]

        with patch.object(daily, "pipeline", response):
            self.assertEqual(daily.verify("case", minimum=1)[1]["workers"], 2)
            with self.assertRaisesRegex(ValueError, "worker/ci.json"):
                daily.verify("case", minimum=2)
            files["host"]["content"] += " "
            with self.assertRaisesRegex(ValueError, "integrity"):
                daily.verify("case", minimum=1)

    def test_counter_is_required_and_cannot_be_a_boolean(self):
        for suite in ("python", "cargo"):
            spec = dict(args=[suite], requires={})
            data = dict(passed=True, suite=suite, os="linux", arch="aarch64")
            for count in (None, False, True, 0, -1, "1", 1.5):
                if count is not None:
                    data["tests_passed"] = count
                with self.subTest(suite=suite, count=count), self.assertRaises(ValueError):
                    daily.check_result("ci", spec, data)
        with self.assertRaises(ValueError):
            json.loads('{"passed": false, "passed": true}', object_pairs_hook=daily.unique_object)

    def test_requested_fields_bounds_and_counts(self):
        good = dict(k=5, matches=[[1], [2]], zero=0)
        daily.check_rules(good, fields=["zero"], ranges=[("k", "5", "5")], samples=[("matches", "2")])
        for rule in (dict(minimum=0), dict(fields=["missing"]), dict(fields=["absent"]),
                     dict(ranges=[("k", "0", "4")]), dict(ranges=[("k", "0", "inf")]),
                     dict(ranges=[("ok", "0", "1")]), dict(ranges=[("temperature", "0", "10")]),
                     dict(samples=[("matches", "1")]), dict(samples=[("other", "2")])):
            with self.subTest(rule=rule), self.assertRaises(ValueError):
                daily.check_rules(dict(good, absent=None, other="ab", ok=True, temperature=float("nan")), **rule)

    def test_retrieval_checks_actual_hit_rows_and_scores(self):
        spec = dict(args=["2"], requires={"gpu": "apple"})
        result = dict(backend="mps", k=2, dimensions=64, corpus_rows=20,
                      matches=[[dict(row=5, cosine=0.9), dict(row=3, cosine=0.4)]])
        self.assertEqual(daily.check_result("retrieval", spec, result), "mps")
        for patch_hit in (dict(row=5), dict(row=20), dict(row=-1), dict(row=True), dict(cosine=1.1),
                          dict(cosine=0.95), dict(cosine=float("nan")), dict(cosine="0.5")):
            bad = copy.deepcopy(result)
            bad["matches"][0][1].update(patch_hit)
            with self.subTest(patch_hit=patch_hit), self.assertRaises(ValueError):
                daily.check_result("retrieval", spec, bad)


if __name__ == "__main__":
    unittest.main()
