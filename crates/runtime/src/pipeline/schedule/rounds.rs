//! Resolve ties in the unit-duration model. A proposed order can only
//! improve the predicted number of waves. It cannot reserve a grant, hold
//! an available slot for the next wave, or start a stage that isn't ready.
use super::{MAX_STAGES, Stage};

struct Search {
    parents: Vec<u32>,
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
        let ready = self.ready(pending, MAX_STAGES);
        let mut required = 0;
        for h in 1..=left {
            // All these stages must start before the final h-1 waves.
            // What cannot fit after this wave must already be ready.
            let due = self.critical[h] & pending;
            let need = (due.count_ones() as usize).saturating_sub((left - h) * self.width);
            let eligible = due & ready;
            let count = eligible.count_ones() as usize;
            if need > self.width || need > count {
                return false;
            }
            if need == count {
                required |= eligible;
            }
        }

        // A blocked job can start next wave only if all its unfinished
        // parents can run now, alongside the already mandatory stages.
        let mut late = 0;
        if ready.count_ones() as usize > self.width && (required.count_ones() as usize) < self.width
        {
            let mut blocked = pending & !ready;
            while blocked != 0 {
                let i = blocked.trailing_zeros() as usize;
                blocked &= blocked - 1;
                let parents = self.parents[i] & pending;
                if parents & !ready != 0 || (parents | required).count_ones() as usize > self.width
                {
                    late |= 1 << i;
                }
            }
            if !self.fits_after_next(late, left) {
                return false;
            }
        }
        self.batches(pending, left, required, ready & !required, late)
    }

    fn fits_after_next(&self, late: u32, left: usize) -> bool {
        for h in 1..left {
            let count = (late & self.critical[h]).count_ones() as usize;
            if count == 0 {
                break;
            }
            // Subtract the current wave, the next one and the h-1 waves
            // needed after these stages start.
            if count > (left - h - 1) * self.width {
                return false;
            }
        }
        true
    }

    fn batches(&mut self, pending: u32, left: usize, picked: u32, options: u32, late: u32) -> bool {
        if self.budget == 0 {
            return false;
        }
        self.budget -= 1;
        // Moving a ready unit job into an idle slot cannot delay a successor.
        let slots = self.width - picked.count_ones() as usize;
        if slots == 0 || slots >= options.count_ones() as usize {
            let batch = if slots == 0 { picked } else { picked | options };
            self.plan[left] = batch;
            return self.fits(pending ^ batch, left - 1);
        }

        // Prefer earlier labels. Deferring the last option makes all its
        // descendants unavailable next wave. Prune that whole branch if
        // they can no longer fit by their deadlines.
        let last = options.ilog2() as usize;
        let rest = options ^ (1 << last);
        let deferred = late | self.descendants[last];
        if self.fits_after_next(deferred, left)
            && self.batches(pending, left, picked, rest, deferred)
        {
            return true;
        }
        self.batches(pending, left, picked | (1 << last), rest, late)
    }
}

pub(super) fn improve(order: &mut [&Stage], width: usize) {
    let n = order.len();
    if width <= 1 || width >= n {
        return;
    }
    let mut search = Search {
        parents: vec![0; n],
        descendants: [0; MAX_STAGES],
        critical: [0; MAX_STAGES + 1],
        width,
        budget: 4096,
        plan: [0; MAX_STAGES + 1],
    };
    // The sink labels already form a topological order.
    let mut lower = n.div_ceil(width);
    for (i, stage) in order.iter().enumerate().rev() {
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
        for parent in &stage.needs {
            let j = order[..i].iter().position(|s| s.id == *parent).unwrap();
            search.parents[i] |= 1 << j;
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
