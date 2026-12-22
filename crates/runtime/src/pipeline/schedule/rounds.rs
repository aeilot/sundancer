//! Resolve ties in the unit-duration model. A proposed order can only
//! improve the predicted number of waves. It cannot reserve a grant, hold
//! an available slot for the next wave, or start a stage that isn't ready.
use super::{MAX_STAGES, Stage};

struct Search {
    parents: Vec<u32>,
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
        for (i, parents) in self.parents.iter().enumerate() {
            if pending & (1 << i) != 0 && pending & parents == 0 {
                batch |= 1 << i;
                if batch.count_ones() as usize == limit {
                    break;
                }
            }
        }
        batch
    }

    fn fits(&mut self, pending: u32, left: usize) -> bool {
        if pending == 0 {
            return true;
        }
        if left == 0 {
            return false;
        }
        // All jobs in critical[h] need a slot before the final h-1
        // waves. Recheck after every choice, especially when many branches
        // must finish before a common serial tail. Don't spend the search
        // budget exploring permutations that cannot meet that deadline.
        for h in 1..left {
            let demand = (self.critical[h] & pending).count_ones() as usize;
            if demand > (left - h + 1) * self.width {
                return false;
            }
        }
        let ready = self.ready(pending, MAX_STAGES);
        let required = self.critical[left] & pending;
        if required & !ready != 0 || required.count_ones() as usize > self.width {
            return false;
        }
        // With unit jobs, moving ready work into an idle slot can only
        // release successors earlier. Try full batches in label order.
        let available = ready.count_ones() as usize;
        let omit = available.saturating_sub(self.width);
        let optional = ready & !required;
        let mut skip = if omit == 0 { 0 } else { optional };
        loop {
            if self.budget == 0 {
                return false;
            }
            self.budget -= 1;
            if skip.count_ones() as usize == omit {
                let batch = ready ^ skip;
                self.plan[left] = batch;
                if self.fits(pending ^ batch, left - 1) {
                    return true;
                }
            }
            if skip == 0 {
                return false;
            }
            // Visit the previous subset, including only optional stages.
            skip = (skip - 1) & optional;
        }
    }
}

pub(super) fn improve(order: &mut [&Stage], width: usize) {
    let n = order.len();
    if width <= 1 || width >= n {
        return;
    }
    let mut search = Search {
        parents: vec![0; n],
        critical: [0; MAX_STAGES + 1],
        width,
        budget: 4096,
        plan: [0; MAX_STAGES + 1],
    };
    // The sink labels already form a topological order.
    let mut descendants = [0u32; MAX_STAGES];
    let mut lower = n.div_ceil(width);
    for (i, stage) in order.iter().enumerate().rev() {
        // If k descendants each need h waves from their own start,
        // the last of them starts at least ceil(k / width) waves after
        // this stage. Count shared descendants only once at each depth.
        let mut span = 1;
        for h in 1..=n {
            let k = (descendants[i] & search.critical[h]).count_ones() as usize;
            if k == 0 {
                break;
            }
            span = span.max(h + k.div_ceil(width));
        }
        lower = lower.max(span);
        for mask in &mut search.critical[1..=span] {
            *mask |= 1 << i;
        }
        for parent in &stage.needs {
            let j = order[..i].iter().position(|s| s.id == *parent).unwrap();
            search.parents[i] |= 1 << j;
            descendants[j] |= descendants[i] | (1 << i);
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
                let mut bits = batch;
                while bits != 0 {
                    order[i] = original[bits.trailing_zeros() as usize];
                    bits &= bits - 1;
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
