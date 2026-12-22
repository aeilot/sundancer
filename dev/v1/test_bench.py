"""Fast checks for the scoring contract. No native executable required."""
import hashlib
import json
import math
from pathlib import Path
import tempfile
import unittest

from bench import (PRICES, SCHEMA, SUITES, attempt_ms, blocks, compare, cost, ideal_matrix, ideal_shared,
                   read_prices, relative, roi_interval, summarize, totals)
from bench_replay import replay


def sample(**metrics):
    row = dict(verified=2, attempts=2, model_calls=0, wall_ms=1000, worker_ms=1000)
    row.update(metrics)
    return row


class Replay(unittest.TestCase):
    def setUp(self):
        def arm(old):
            trial = sample() if old else sample(wall_ms=250, worker_ms=250)
            return dict(schema=SCHEMA, host={"os": "test"}, binary_sha256="old" if old else "new",
                        matrix_scale=1, matrix_tasks=8, matrix_slots=1, prices=dict(PRICES, attempt=0, worker_s=2),
                        samples={"system": [trial, trial, sample()]}, summary={"system": {"roi": 999}},
                        blocks=[dict(n=2, first=old, warmup={"system": sample(wall_ms=50)}),
                                dict(n=1, first=not old, warmup={"system": sample(wall_ms=50)})])

        self.report = dict(arm(False), reference=arm(True), baseline_sha256="old", roi=999)

    def test_recomputes_both_arms_and_omits_matching_blocks(self):
        result = replay(self.report)
        self.assertEqual(result["verified_per_arm"], 6)
        self.assertAlmostEqual(result["roi"], 400)
        self.assertAlmostEqual(result["blocks"][0]["roi_without_block"], 100)
        self.assertAlmostEqual(result["blocks"][1]["roi_without_block"], 400)
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "prices.json"
            path.write_text('{"attempt": 1}')
            revised = replay(self.report, path)
        self.assertEqual(revised["prices"]["worker_s"], 2)
        self.assertEqual(revised["summary"]["system"]["cost"], 2.5)
        self.assertAlmostEqual(revised["roi"], 100 * math.sqrt(4 * 4 / 2.5))
        self.assertEqual(self.report["prices"]["attempt"], 0)

    def test_totals_count_the_slow_trial_ignore_warmups_and_reprice_both_arms(self):
        self.report["totals"] = {"verified": 999}
        self.report["reference"]["totals"] = {"cost": 999}
        result = replay(self.report, max_ms=500)
        self.assertNotIn("roi", result)
        current = result["totals"]["candidate"]
        self.assertEqual(current, dict(trials=3, verified=6, attempts=6, model_calls=0, total_tokens=0,
                                       wall_ms=1500, worker_ms=1500, cost=3, verified_per_s=4, verified_per_unit=2))
        self.assertEqual(result["totals"]["reference"]["wall_ms"], 3000)
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "prices.json"
            path.write_text('{"attempt": 1}')
            revised = replay(self.report, path)
        self.assertEqual(revised["totals"]["candidate"]["cost"], 9)
        self.assertEqual(revised["totals"]["reference"]["cost"], 12)

    def test_does_not_publish_an_index_after_a_failed_limit(self):
        self.report["max_ms"] = 500
        self.assertNotIn("roi", replay(self.report))
        self.assertIn("roi", replay(self.report, max_ms=1500))
        result = replay(self.report, max_ms=1500, max_cost_ratio=0.1)
        self.assertNotIn("roi", result)
        self.assertNotIn("blocks", result)
        self.assertNotIn("matched_blocks", replay(self.report, matched_blocks=True))

    def test_matched_blocks_keep_unequal_lengths_and_reprice_observations(self):
        # The second block is faster but costlier. Only drawing it twice
        # makes the cost median exceed the reference.
        self.report["samples"]["system"][-1] = sample(wall_ms=500, worker_ms=1500)
        self.assertNotIn("matched_blocks", replay(self.report))
        result = replay(self.report, matched_blocks=True)["matched_blocks"]
        self.assertTrue(result["exhaustive"])
        self.assertEqual((result["draws"], result["strict_passes"]), (4, 3))
        low, high = result["roi_interval_95"]
        self.assertAlmostEqual(low, 100 * math.sqrt(2 / 1.5))
        self.assertAlmostEqual(high, 400)
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "prices.json"
            path.write_text('{"attempt": 1}')
            revised = replay(self.report, path, matched_blocks=True)["matched_blocks"]
        self.assertAlmostEqual(revised["cases"]["system"][1], 100 * math.sqrt(4 * 4 / 2.5))

    def test_matched_resampling_keeps_correlated_changes_together(self):
        for old, arm in enumerate((self.report, self.report["reference"])):
            arm["blocks"] = [dict(first=i % 2 != old, n=1, warmup={"system": sample()}) for i in range(6)]
            arm["samples"]["system"] = [sample(wall_ms=t * (1 + old), worker_ms=t)
                                          for t in (50, 50, 500, 500, 5000, 5000)]
        result = replay(self.report, matched_blocks=True)["matched_blocks"]
        self.assertFalse(result["exhaustive"])
        self.assertEqual((result["draws"], result["strict_passes"]), (5000, 5000))
        for value in result["roi_interval_95"]:
            self.assertAlmostEqual(value, 100 * math.sqrt(2))
        for side in (self.report, self.report["reference"]):
            side["blocks"] = side["blocks"][:1]
            side["samples"]["system"] = side["samples"]["system"][:1]
        with self.assertRaisesRegex(ValueError, "at least two blocks"):
            replay(self.report, matched_blocks=True)

    def test_shared_trials_require_equal_scheduling_prices_and_full_calibration(self):
        self.assertNotIn("shared", SUITES["all"])
        row = sample(verified=4, attempts=4, calibration=6, calibration_ms=2000, calibration_worker_ms=1561,
                     limited=1, regular=3, slow=0, limited_ms=200, regular_ms=200, slow_ms=380)
        for arm in (self.report, self.report["reference"]):
            arm.update(roi_attempt_ms=0, samples={"shared": [row] * 3})
            for block in arm["blocks"]:
                block.update(warmup={"shared": row})
        self.assertEqual(replay(self.report)["verified_per_arm"], 12)
        for change in (dict(calibration=4), dict(limited=2, regular=2), dict(regular=2), dict(regular=2.5, slow=0.5),
                       dict(limited_ms=0), dict(attempts=6), dict(calibration_ms=0), dict(calibration_worker_ms=1564)):
            with self.subTest(change=change), self.assertRaises(ValueError):
                summarize("shared", [dict(row, **change)], PRICES)
        self.report["reference"]["roi_attempt_ms"] = 10
        with self.assertRaises(ValueError):
            replay(self.report)

    def test_shared_bounds_and_cold_cost_follow_the_prices(self):
        self.assertEqual(ideal_shared("dispatch", PRICES), (400, 324))
        self.assertEqual(ideal_shared("shared", PRICES), (580, 504))
        # A large fixed price makes the faster split preferable.
        high = dict(PRICES, attempt=2)
        self.assertAlmostEqual(ideal_shared("shared", high)[1], 580 * 8.98)
        row = sample(verified=4, attempts=4, calibration=6, limited=1, regular=3, slow=0,
                     limited_ms=200, regular_ms=200, slow_ms=380)
        rows = [dict(row, wall_ms=t, worker_ms=t, calibration_ms=c, calibration_worker_ms=w)
                for t, c, w in [(800, 2100, 1563), (810, 2300, 1560), (820, 2000, 1561)]]
        result = summarize("shared", rows, PRICES)
        self.assertEqual(result["with_calibration"], dict(attempts=10, cost=2.47, wall_ms=2900))
        self.assertEqual(result["ideal_throughput_fraction"], 580 / 810)
        self.assertAlmostEqual(result["ideal_roi_fraction"], math.sqrt(504 / (810 * .85)))

    def test_dispatch_checks_the_fixed_split_and_first_target(self):
        self.assertNotIn("dispatch", SUITES["all"])
        row = sample(verified=3, attempts=3, calibration=6, calibration_ms=2000, calibration_worker_ms=1562,
                     limited=1, regular=1, slow=1, limited_ms=200, regular_ms=200, slow_ms=380,
                     first_regular=0, first_slow=1, initial_slow=1)
        self.assertEqual(summarize("dispatch", [row], PRICES)["verified_per_s"], 3)
        for change in (dict(regular=2, slow=0), dict(first_slow=2), dict(first_regular=1),
                       dict(limited=0, slow=2), dict(initial_slow=0), dict(initial_slow=2)):
            with self.assertRaises(ValueError):
                summarize("dispatch", [dict(row, **change)], PRICES)

    def test_two_long_jobs_can_share_a_device_in_the_first_wave(self):
        self.assertNotIn("multi-slot", SUITES["all"])
        self.assertEqual(ideal_shared("multi-slot", PRICES), (400, 496))
        row = sample(verified=4, attempts=4, worker_ms=1200, wall_ms=400, calibration=6, calibration_ms=2000,
                     calibration_worker_ms=1602, short_a=1, short_b=1, long=2, short_a_ms=200, short_b_ms=200,
                     long_ms=400, initial_long=2)
        result = summarize("multi-slot", [row], PRICES)
        self.assertEqual(result["ideal_roi_fraction"], 1)
        self.assertEqual(result["with_calibration"]["attempts"], 10)
        summarize("multi-slot", [dict(row, initial_long=1)], PRICES)
        for change in (dict(long=3, short_b=0), dict(initial_long=0), dict(initial_long=3),
                       dict(initial_long=True), dict(calibration=4)):
            with self.assertRaises(ValueError):
                summarize("multi-slot", [dict(row, **change)], PRICES)

    def test_three_slots_can_interleave_short_jobs_with_three_long_ones(self):
        self.assertNotIn("three-slots", SUITES["all"])
        duration, product = ideal_shared("three-slots", PRICES)
        self.assertEqual(duration, 700)
        self.assertAlmostEqual(product, 700 * 1.97)
        row = sample(verified=7, attempts=7, calibration=8, calibration_ms=4100, calibration_worker_ms=3204,
                     long_a=1, long_b=1, long_c=1, short=4, long_a_ms=500, long_b_ms=500, long_c_ms=500,
                     short_ms=100, initial_short=1)
        score = summarize("three-slots", [row], PRICES)
        self.assertEqual(score["with_calibration"]["attempts"], 15)
        for change in (dict(calibration=6), dict(long_b=2, short=3), dict(initial_short=2),
                       dict(short=5, long_a=0), dict(short_ms=0), dict(calibration_worker_ms=3205)):
            with self.assertRaises(ValueError):
                summarize("three-slots", [dict(row, **change)], PRICES)

    def test_rejects_incomplete_or_incompatible_trials(self):
        ref = self.report["reference"]
        for obj, key, change in [(ref, "host", {}), (ref, "matrix_scale", 5), (ref, "binary_sha256", "other"),
                                 (ref["blocks"][1], "first", True), (ref["blocks"][0], "warmup", {}),
                                 (ref["samples"]["system"][0], "attempts", 3), (ref["samples"], "system", [sample()])]:
            old = obj[key]
            obj[key] = change
            with self.subTest(key=key), self.assertRaises(ValueError):
                replay(self.report)
            obj[key] = old


class Scoring(unittest.TestCase):
    def test_layered_pipeline_has_a_four_wave_schedule_and_distinct_outputs(self):
        from bench_policy import _layered_stages

        stages = _layered_stages("write", "digest")
        self.assertEqual([s["args"] for s in stages], [[str(i)] for i in range(1, 25)])
        self.assertEqual(sum(len(s["needs"]) for s in stages), 96)
        done = set()
        for batch in (range(6), range(6, 12), (12, 13, 14, 15, 22, 23), range(16, 22)):
            for i in batch:
                self.assertTrue(set(stages[i]["needs"]) <= done)
            done.update(stages[i]["id"] for i in batch)
        self.assertEqual(len(done), 24)

    def test_layered_pipeline_scores_only_complete_matching_runs(self):
        self.assertTrue(set(SUITES["layered"]).isdisjoint(SUITES["all"]))
        for label, delay in zip(SUITES["layered"], (25, 250)):
            row = sample(verified=24, attempts=24, delay_ms=delay, slots=6, edges=96,
                         wall_ms=5 * delay, worker_ms=24 * delay, first_leaf_ms=2 * delay)
            score = summarize(label, [row], PRICES)
            self.assertEqual(score["ideal_throughput_fraction"], 0.8)
            self.assertAlmostEqual(score["ideal_roi_fraction"], math.sqrt(0.8))
            for change in (dict(verified=23), dict(attempts=25), dict(slots=8), dict(edges=95),
                           dict(delay_ms=100), dict(first_leaf_ms=5 * delay + 1)):
                with self.assertRaises(ValueError):
                    summarize(label, [dict(row, **change)], PRICES)

    def test_grant_sweep_checks_distinct_programs_and_includes_preview(self):
        self.assertTrue(set(SUITES["grants"]).isdisjoint(SUITES["all"]))
        row = sample(verified=16, attempts=16, grants=16, preview_ms=50, run_ms=950)
        for label in SUITES["grants"]:
            self.assertEqual(summarize(label, [row], PRICES)["verified_per_s"], 16)
            for bad in [dict(row, grants=15), dict(row, preview_ms=1000), dict(row, attempts=17),
                        dict(row, run_ms=0), dict(row, preview_ms=0, run_ms=1000)]:
                with self.assertRaises(ValueError):
                    summarize(label, [bad], PRICES)

    def test_many_file_trials_are_separate_and_require_the_full_manifest(self):
        self.assertEqual(len(SUITES["all"]), 7)
        self.assertNotIn("snapshot", SUITES["all"])
        row = sample(input_files=64, input_bytes=1048576, verified_objects=65)
        self.assertEqual(summarize("snapshot", [row], PRICES)["verified_per_s"], 2)
        for bad in [sample(), dict(row, verified_objects=64), dict(row, input_bytes=0)]:
            with self.assertRaises(ValueError):
                summarize("snapshot", [bad], PRICES)

    def test_price_overrides_are_shared_and_do_not_change_defaults(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "prices.json"
            path.write_text('{"worker_s": 0.25}')
            self.assertEqual(read_prices(path), dict(PRICES, worker_s=0.25))
            self.assertEqual(read_prices(None)["worker_s"], 1)
            for invalid in ([], {"worker_s": -1}, {"attempt": True}, {"other": 0},
                            {"worker_s": float("inf")}, {"attempt": 0, "worker_s": 0}):
                path.write_text(json.dumps(invalid))
                with self.subTest(prices=invalid), self.assertRaises(ValueError):
                    read_prices(path)
            self.assertEqual(read_prices(path, chat_only=True)["attempt"], 0)

    def test_receipt_and_download_must_both_match_the_requested_output(self):
        from bench_policy import verified_samples

        summary = dict(tasks=2, valid=2, attempts=2, retried=0)
        samples = []
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for arg in ("1", "2"):
                expected = (arg + "\n").encode()
                (root / arg).mkdir()
                (root / arg / "value.txt").write_bytes(expected)
                artifact = dict(name="value.txt", digest=hashlib.sha256(expected).hexdigest())
                receipt = dict(program=dict(digest="script"), elapsed_ms=20, artifacts=[artifact])
                samples.append(dict(attempt=arg, task=arg, args=[arg], receipt=receipt))

            def check():
                report = dict(verified=2, missing=0, samples=samples)
                (root / "report.json").write_text(json.dumps(report))
                return verified_samples(summary, root, 2, "script")

            self.assertEqual(check(), samples)
            for field, value in [("task", "1"), ("attempt", "1"), ("args", ["2", "3"])]:
                old = samples[1][field]
                samples[1][field] = value
                with self.subTest(field=field), self.assertRaises(AssertionError):
                    check()
                samples[1][field] = old
            (root / "2" / "value.txt").write_bytes(b"wrong")
            with self.assertRaises(AssertionError):
                check()
            (root / "2" / "value.txt").write_bytes(b"2\n")
            samples[1]["receipt"]["artifacts"][0]["digest"] = "wrong"
            with self.assertRaises(AssertionError):
                check()

    def test_interleaving_keeps_the_requested_repeats_and_swaps_order(self):
        self.assertEqual(list(blocks(11, 5)), [
            (0, "reference", 5), (0, "current", 5),
            (1, "current", 5), (1, "reference", 5),
            (2, "reference", 1), (2, "current", 1)])

    def test_scheduler_price_uses_the_same_relative_units_as_scoring(self):
        self.assertEqual(attempt_ms(PRICES), 10)
        self.assertEqual(attempt_ms(dict(PRICES, worker_s=0.025)), 400)
        self.assertEqual(attempt_ms(dict(PRICES, attempt=0.0003, worker_s=0.2)), 2)
        self.assertEqual(attempt_ms(dict(PRICES, attempt=0)), 0)
        for price in [0, 1e-10]:
            with self.assertRaises(ValueError):
                attempt_ms(dict(PRICES, worker_s=price))

    def test_equal_weight_on_verified_output_per_time_and_per_unit(self):
        prices = dict(PRICES, attempt=0)
        ref = summarize("system", [sample()], prices)
        fast = summarize("system", [sample(wall_ms=500)], prices)
        cheap = summarize("system", [sample(worker_ms=500)], prices)
        both = summarize("system", [sample(wall_ms=500, worker_ms=500)], prices)
        self.assertEqual(relative(ref, ref), 100)
        self.assertAlmostEqual(relative(fast, ref), 100 * math.sqrt(2))
        self.assertAlmostEqual(relative(cheap, ref), relative(fast, ref))
        self.assertEqual(relative(both, ref), 200)

    def test_missing_or_duplicate_work_and_invalid_metrics_fail_closed(self):
        for row in [sample(verified=1), sample(attempts=3), sample(model_calls=1),
                    sample(total_tokens=1), sample(cached_input_tokens=1),
                    sample(worker_ms=-1), sample(wall_ms=0), sample(wall_ms=math.nan)]:
            with self.subTest(row=row), self.assertRaises(ValueError):
                summarize("system", [row], PRICES)
        with self.assertRaises(ValueError):
            summarize("system", [], PRICES)

    def test_provider_accounting_includes_both_master_turns_and_the_analyst(self):
        row = sample(model_calls=3, reported_calls=3, input_tokens=2800, cached_input_tokens=1000,
                     cache_write_tokens=0, output_tokens=700, total_tokens=4500)
        prices = dict(PRICES, cached_input_1k=0.1, output_1k=4)
        self.assertAlmostEqual(cost(row, prices), 1.02 + 2.8 + 0.1 + 2.8)
        combined = totals({"system": [sample()], "chat": [row]}, prices)
        self.assertEqual(combined["model_calls"], 3)
        self.assertEqual(combined["total_tokens"], 4500)
        self.assertAlmostEqual(combined["cost"], 2.04 + 2.8 + 0.1 + 2.8)
        summarize("chat", [row], prices)
        measured = dict(row, work_mib=64, work_mib_per_s=64)
        result = summarize("chat", [measured], prices)
        self.assertAlmostEqual(result["work_mib_per_unit"], 64 / cost(row, prices))
        for bad in [row, dict(measured, work_mib=1), dict(measured, work_mib_per_s=32)]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                summarize("chat", [measured, bad], prices)
        for bad in [dict(reported_calls=2), dict(input_tokens=3800), dict(total_tokens=5500)]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                summarize("chat", [dict(row, **bad)], prices)

    def test_chat_work_counts_whole_iterations_on_the_expected_input(self):
        from bench_chat import work_mib

        measurement = dict(args=["1"], unit="MiB/s", input="sha256-" + hashlib.sha256(bytes(1 << 20)).hexdigest(),
                           elapsed_seconds=1.02, throughput=round(31 / 1.02, 6))
        self.assertEqual(work_mib(measurement), 31)
        for bad in [dict(input="wrong"), dict(args=["2"]), dict(unit="MB/s"), dict(throughput=0),
                    dict(elapsed_seconds=0.5), dict(throughput=10.5)]:
            with self.subTest(bad=bad), self.assertRaises(AssertionError):
                work_mib(dict(measurement, **bad))

    def test_one_expensive_or_late_sample_disqualifies_even_with_a_good_median(self):
        rows = [sample(wall_ms=n) for n in range(1, 20)]
        self.assertIsNone(summarize("system", rows, PRICES)["p95_ms"])
        rows.append(sample(worker_ms=2000, wall_ms=100))
        result = summarize("system", rows, PRICES, budget=1.5, deadline=50)
        self.assertEqual(result["p95_ms"], 19)
        self.assertFalse(result["within_budget"])
        self.assertFalse(result["within_deadline"])

    def test_time_and_roi_can_have_different_optima(self):
        floor, best_product = ideal_matrix("offline", 1, PRICES)
        self.assertEqual(floor, 700)
        self.assertAlmostEqual(best_product, 800 * 0.88)
        row = sample(attempts=8, verified=8, ideal_ms=700, wall_ms=700, worker_ms=1100)
        result = summarize("offline", [row], PRICES)
        self.assertEqual(result["ideal_throughput_fraction"], 1)
        self.assertLess(result["ideal_roi_fraction"], 1)
        with self.assertRaises(ValueError):
            summarize("offline", [row], PRICES, scale=10)

    def test_scaled_workloads_count_full_and_partial_waves(self):
        self.assertEqual(ideal_matrix("local", 5, PRICES, tasks=33, slots=4)[0], 625)
        self.assertEqual(ideal_matrix("online", 1, PRICES, tasks=32, slots=4)[0], 700)
        row = sample(attempts=32, verified=32, ideal_ms=700, wall_ms=900, worker_ms=4400)
        result = summarize("offline", [row], PRICES, tasks=32, slots=4)
        self.assertAlmostEqual(result["verified_per_s"], 32 / 0.9)
        with self.assertRaises(ValueError):
            summarize("offline", [row], PRICES, tasks=32, slots=3)

    def test_equal_chat_medians_pass_without_a_tolerance_for_extra_work(self):
        # Middle pairs from a paired run. Both medians are 2,063 worker ms.
        def chat(first, second):
            rows = [sample(worker_ms=n, model_calls=3, reported_calls=3, total_tokens=4500,
                           input_tokens=2800, cached_input_tokens=1000, cache_write_tokens=0, output_tokens=700)
                    for n in (first, second)]
            return summarize("chat", rows, PRICES)

        baseline = chat(2060, 2066)
        current = chat(2062, 2064)
        compare(current, baseline, max_cost_ratio=1)
        self.assertEqual(current["cost"], 6.583)
        self.assertEqual(current["cost_ratio"], 1)
        self.assertEqual(current["roi"], 100)
        extra = chat(2062, 2065)
        compare(extra, baseline, max_cost_ratio=1)
        self.assertNotIn("roi", extra)

    def test_exact_price_and_ratio_limits_are_inclusive(self):
        def run(ms, budget=None):
            return summarize("system", [sample(worker_ms=ms)], PRICES, budget=budget)

        self.assertTrue(run(6, 0.026)["within_budget"])
        self.assertFalse(run(6, math.nextafter(0.026, 0))["within_budget"])
        current = run(103)
        compare(current, run(100), max_cost_ratio=1.025)
        self.assertEqual(current["cost_ratio"], 1.025)
        self.assertIn("roi", current)
        tighter = run(103)
        compare(tighter, run(100), max_cost_ratio=math.nextafter(1.025, 0))
        self.assertNotIn("roi", tighter)

    def test_speed_limit_uses_the_equal_workload_times_directly(self):
        reference = summarize("system", [sample(wall_ms=27)], PRICES)
        current = summarize("system", [sample(wall_ms=10)], PRICES)
        compare(current, reference, min_speedup=2.7)
        self.assertIn("roi", current)
        self.assertEqual(current["speedup"], 2.7)
        compare(current, reference, min_speedup=math.nextafter(2.7, math.inf))
        self.assertNotIn("roi", current)

    def test_cost_and_speed_cannot_compensate_for_a_missed_limit(self):
        ref = summarize("system", [sample()], PRICES)
        expensive = summarize("system", [sample(worker_ms=1200, wall_ms=250)], PRICES)
        cheap = summarize("system", [sample(worker_ms=100, wall_ms=1100)], PRICES)
        compare(expensive, ref, max_cost_ratio=1)
        compare(cheap, ref, min_speedup=1)
        self.assertNotIn("roi", expensive)
        self.assertNotIn("roi", cheap)
        exact = summarize("system", [sample()], PRICES)
        compare(exact, ref, max_cost_ratio=1, min_speedup=1)
        self.assertEqual(exact["roi"], 100)

    def test_resampling_uses_complete_rows_and_needs_enough_data(self):
        baseline = [sample()] * 20
        current = [sample(wall_ms=500, worker_ms=500)] * 20
        prices = dict(PRICES, attempt=0)
        self.assertIsNone(roi_interval(current[:-1], baseline, prices))
        self.assertEqual(roi_interval(current, baseline, prices), [200, 200])


if __name__ == "__main__":
    unittest.main()
