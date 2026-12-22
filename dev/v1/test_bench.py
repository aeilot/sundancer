"""Fast checks for the scoring contract. No native executable required."""
import math
import unittest

from bench import PRICES, attempt_ms, blocks, compare, cost, ideal_matrix, relative, roi_interval, summarize


def sample(**metrics):
    row = dict(verified=2, attempts=2, model_calls=0, wall_ms=1000, worker_ms=1000)
    row.update(metrics)
    return row


class Scoring(unittest.TestCase):
    def test_interleaving_keeps_the_requested_repeats_and_swaps_order(self):
        self.assertEqual(list(blocks(11, 5)), [
            (0, "reference", 5), (0, "current", 5),
            (1, "current", 5), (1, "reference", 5),
            (2, "reference", 1), (2, "current", 1)])

    def test_scheduler_price_uses_the_same_relative_units_as_scoring(self):
        self.assertEqual(attempt_ms(PRICES), 10)
        self.assertEqual(attempt_ms(dict(PRICES, worker_s=0.025)), 400)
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
        summarize("chat", [row], prices)
        for bad in [dict(reported_calls=2), dict(input_tokens=3800), dict(total_tokens=5500)]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                summarize("chat", [dict(row, **bad)], prices)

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
