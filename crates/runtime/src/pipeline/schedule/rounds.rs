//! Resolve ties in the unit-duration model. A proposed order can only
//! improve the predicted number of waves. It cannot reserve a grant, hold
//! an available slot for the next wave, or start a stage that isn't ready.
use super::{MAX_STAGES, Stage};

struct Search {
    parents: Vec<u32>,
    // Stages starting a chain of length h must run with h waves left.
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
        if pending.count_ones() as usize > left * self.width {
            return false;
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
    let mut height = [1usize; MAX_STAGES];
    for (i, stage) in order.iter().enumerate().rev() {
        search.critical[height[i]] |= 1 << i;
        for parent in &stage.needs {
            let j = order[..i].iter().position(|s| s.id == *parent).unwrap();
            search.parents[i] |= 1 << j;
            height[j] = height[j].max(height[i] + 1);
        }
    }
    let all = u32::MAX >> (MAX_STAGES - n);
    let mut pending = all;
    let mut current = 0;
    while pending != 0 {
        pending ^= search.ready(pending, width);
        current += 1;
    }
    let lower = n.div_ceil(width).max(*height[..n].iter().max().unwrap());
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
