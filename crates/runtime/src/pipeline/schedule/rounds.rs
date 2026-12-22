//! Resolve ties in the unit-duration model. A proposed order can only
//! improve the predicted number of waves. It cannot reserve a grant, hold
//! an available slot for the next wave, or start a stage that isn't ready.
use super::{MAX_STAGES, Stage};

struct Search {
    parents: [u32; MAX_STAGES],
    descendants: [u32; MAX_STAGES],
    // critical[h] includes every stage needing at least h waves from
    // its start until all of its descendants have finished.
    critical: [u32; MAX_STAGES + 1],
    width: usize,
    budget: usize,
    plan: [u32; MAX_STAGES + 1],
}

impl Search {
    fn ready(&self, pending: u32, limit: usize) -> u32 {
        let mut batch = 0u32;
        for i in super::bits(pending) {
            if pending & self.parents[i] == 0 {
                batch |= 1 << i;
                if batch.count_ones() as usize == limit {
                    break;
                }
            }
        }
        batch
    }

    // Search a set of ready stages together when its internal order
    // cannot affect feasibility. A newly released stage can swap with any
    // ready stage scheduled later if all its descendants also need that
    // ready stage. This includes sinks and stages before a common barrier.
    fn batch_waves(&self, pending: u32, ready: u32, left: usize) -> usize {
        let mut waves = (ready.count_ones() as usize / self.width).clamp(1, left);
        if waves == 1 {
            return waves;
        }
        let common = super::bits(ready).fold(pending, |m, i| m & self.descendants[i]);
        for i in super::bits(pending & !ready) {
            if self.descendants[i] & !common != 0 {
                // Stop before this stage could start, even if all its
                // unfinished parents got the first slots.
                let count = (self.parents[i] & pending).count_ones() as usize;
                waves = waves.min(count.div_ceil(self.width));
            }
        }
        waves
    }

    fn fits(&mut self, pending: u32, left: usize) -> bool {
        if pending == 0 {
            return true;
        }
        if left == 0 {
            return false;
        }
        let ready = self.ready(pending, MAX_STAGES);
        let span = self.batch_waves(pending, ready, left);
        let capacity = span * self.width;
        let after = left - span;
        let mut required = 0;
        for h in 1..=left {
            // All these stages must start before the final h-1 waves.
            // What cannot fit after this batch must already be ready.
            let due = self.critical[h] & pending;
            let later = after.saturating_sub(h - 1) * self.width;
            let need = (due.count_ones() as usize).saturating_sub(later);
            let eligible = due & ready;
            let count = eligible.count_ones() as usize;
            if need > capacity || need > count {
                return false;
            }
            if need == count {
                required |= eligible;
            }
        }

        // A blocked job can start just after this batch only if its
        // remaining parents can run alongside the mandatory stages.
        let mut late = 0;
        if ready.count_ones() as usize > capacity && (required.count_ones() as usize) < capacity {
            for i in super::bits(pending & !ready) {
                let parents = self.parents[i] & pending;
                if parents & !ready != 0 || (parents | required).count_ones() as usize > capacity {
                    late |= 1 << i;
                }
            }
            if !self.fits_after_next(late, after) {
                return false;
            }
        }
        self.batches(pending, left, after, required, ready & !required, late)
    }

    fn fits_after_next(&self, late: u32, after: usize) -> bool {
        for h in 1..=after {
            let count = (late & self.critical[h]).count_ones() as usize;
            if count == 0 {
                break;
            }
            // One wave is lost waiting, then each stage needs at least
            // h-1 more waves after it starts.
            if count > (after - h) * self.width {
                return false;
            }
        }
        true
    }

    fn batches(
        &mut self,
        pending: u32,
        left: usize,
        after: usize,
        picked: u32,
        options: u32,
        late: u32,
    ) -> bool {
        if self.budget == 0 {
            return false;
        }
        self.budget -= 1;
        // Moving a ready unit job into an idle slot cannot delay a successor.
        let slots = (left - after) * self.width - picked.count_ones() as usize;
        if slots == 0 || slots >= options.count_ones() as usize {
            let batch = if slots == 0 { picked } else { picked | options };
            // Only commit on success. A multi-wave batch skips plan
            // indices that a failed branch may otherwise have filled.
            if self.fits(pending ^ batch, after) {
                self.plan[left] = batch;
                return true;
            }
            return false;
        }

        // Prefer earlier labels. Deferring the last option makes all its
        // descendants miss the first wave after this batch. Check
        // whether they can still meet their deadlines.
        let last = options.ilog2() as usize;
        let rest = options ^ (1 << last);
        let deferred = late | self.descendants[last];
        if self.fits_after_next(deferred, after)
            && self.batches(pending, left, after, picked, rest, deferred)
        {
            return true;
        }
        self.batches(pending, left, after, picked | (1 << last), rest, late)
    }
}

pub(super) fn improve(order: &mut [&Stage], width: usize, parents: [u32; MAX_STAGES]) {
    let n = order.len();
    if width <= 1 || width >= n {
        return;
    }
    let mut search = Search {
        parents,
        descendants: [0; MAX_STAGES],
        critical: [0; MAX_STAGES + 1],
        width,
        budget: 4096,
        plan: [0; MAX_STAGES + 1],
    };
    // The sink labels already form a topological order.
    let mut lower = n.div_ceil(width);
    for i in (0..n).rev() {
        // If k descendants each need h waves from their own start,
        // the last of them starts at least ceil(k / width) waves after
        // this stage. Count shared descendants only once at each depth.
        let mut span = 1;
        for h in 1..=n {
            let k = (search.descendants[i] & search.critical[h]).count_ones() as usize;
            if k == 0 {
                break;
            }
            span = span.max(h + k.div_ceil(width));
        }
        lower = lower.max(span);
        for mask in &mut search.critical[1..=span] {
            *mask |= 1 << i;
        }
        for j in super::bits(search.parents[i]) {
            search.descendants[j] |= search.descendants[i] | (1 << i);
        }
    }
    let all = u32::MAX >> (MAX_STAGES - n);
    let mut pending = all;
    let mut current = 0;
    while pending != 0 {
        pending ^= search.ready(pending, width);
        current += 1;
    }
    debug_assert!(lower <= current);
    for waves in lower..current {
        if search.fits(all, waves) {
            let original = order.to_vec();
            let mut i = 0;
            for &batch in search.plan[1..=waves].iter().rev() {
                for j in super::bits(batch) {
                    order[i] = original[j];
                    i += 1;
                }
            }
            return;
        }
        if search.budget == 0 {
            break;
        }
    }
}
