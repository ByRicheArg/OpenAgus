//! What changed of a part rather than all of it: a tile is a megabyte or two of text, heights
//! and paint, and moving a house changes forty letters of it.
//!
//! A delta says which stretches of the bytes the other side has go where, and what is new. It
//! starts with a mark no part's bytes start with, the version it was made from, and what the
//! whole comes to, so one put onto other bytes is found out.

use std::collections::HashMap;

const MARK: &[u8; 8] = b"OMDELTA1";
/// The stretches looked for, in bytes.
const WORD: usize = 16;
/// The largest part a delta gives.
const LARGEST: usize = 1 << 30;

fn sum(b: &[u8]) -> u64 {
    // (FNV over words: to find out a mix-up, not an enemy)
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ b.len() as u64;
    let mut c = b.chunks_exact(8);
    for w in &mut c {
        h = (h ^ u64::from_le_bytes(w.try_into().expect("eight"))).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(23);
    }
    for x in c.remainder() {
        h = (h ^ *x as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn word(b: &[u8], i: usize) -> Option<u128> {
    b.get(i..i + WORD).map(|w| u128::from_le_bytes(w.try_into().expect("sixteen")))
}

fn same(a: &[u8], b: &[u8]) -> usize {
    let n = a.len().min(b.len());
    let words = a.chunks_exact(WORD).zip(b.chunks_exact(WORD)).take_while(|(x, y)| x == y).count() * WORD;
    words + a[words..n].iter().zip(&b[words..n]).take_while(|(x, y)| x == y).count()
}

/// `now` made from `was`, which the other side has as `version`. None when it would save little.
pub fn make(was: &[u8], version: u64, now: &[u8]) -> Option<Vec<u8>> {
    if now.len() > LARGEST || was.len() > LARGEST {
        return None;
    }
    let mut out = MARK.to_vec();
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&sum(now).to_le_bytes());
    out.extend_from_slice(&(now.len() as u32).to_le_bytes());
    let most = now.len() / 2 + 64;
    // (made only when something in the middle moved)
    let mut places: Option<HashMap<u128, u32>> = None;
    // (`from`: where in `was` the next stretch is likely to go on)
    let (mut at, mut from, mut new) = (0, 0, 0);
    let mut put = |new: &[u8], from: usize, len: usize| {
        for v in [new.len(), from, len] {
            out.extend_from_slice(&(v as u32).to_le_bytes());
        }
        out.extend_from_slice(new);
        out.len() <= most
    };
    while at < now.len() {
        let mut n = same(&now[at..], was.get(from..).unwrap_or_default());
        let mut go = from;
        if n < WORD && at + n < now.len() {
            // (a number changed in place: the bytes behind it lie as far along as before, or a few aside)
            let places = places.get_or_insert_with(|| {
                let mut m = HashMap::with_capacity(was.len() / WORD);
                for i in (0..was.len().saturating_sub(WORD - 1)).step_by(WORD) {
                    m.entry(word(was, i).expect("inside")).or_insert(i as u32);
                }
                m
            });
            n = 0;
            if let Some(p) = word(now, at).and_then(|w| places.get(&w)) {
                go = *p as usize;
                n = same(&now[at..], &was[go..]);
            }
        }
        if n == 0 || (n < WORD && at + n < now.len()) {
            at += 1;
            from += 1;
            continue;
        }
        if !put(&now[new..at], go, n) {
            return None;
        }
        at += n;
        from = go + n;
        new = at;
    }
    if new < now.len() && !put(&now[new..], 0, 0) {
        return None;
    }
    Some(out)
}

/// Which version a delta was made from (None: the bytes are a part, whole).
pub fn of(b: &[u8]) -> Option<u64> {
    b.strip_prefix(MARK).and_then(|r| r.get(..8)).map(|v| u64::from_le_bytes(v.try_into().expect("eight")))
}

/// The whole part again. None: it was made from other bytes than these, or is broken.
pub fn put(was: &[u8], delta: &[u8], limit: usize) -> Option<Vec<u8>> {
    let r = delta.strip_prefix(MARK)?.get(8..)?;
    let want = u64::from_le_bytes(r.get(..8)?.try_into().ok()?);
    let len = u32::from_le_bytes(r.get(8..12)?.try_into().ok()?) as usize;
    if len > limit {
        return None;
    }
    let mut r = &r[12..];
    let mut out = Vec::with_capacity(len);
    while !r.is_empty() {
        let n = |i: usize| r.get(i * 4..i * 4 + 4).map(|b| u32::from_le_bytes(b.try_into().expect("four")) as usize);
        let (new, from, same) = (n(0)?, n(1)?, n(2)?);
        r = &r[12..];
        out.extend_from_slice(r.get(..new)?);
        r = &r[new..];
        out.extend_from_slice(was.get(from..from.checked_add(same)?)?);
        if out.len() > len {
            return None;
        }
    }
    (out.len() == len && sum(&out) == want).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(objects: usize) -> Vec<u8> {
        let mut b = Vec::new();
        for i in 0..objects {
            b.extend_from_slice(format!("[object]\r\n0\r\nSceneryobjects\\a\\house{}.sco\r\n{i}\r\n{}.25\r\n{}\r\n0\r\n\r\n", i % 9, i * 7 % 300, i * 13 % 300).as_bytes());
        }
        b.extend((0..300_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8));
        b
    }

    #[test]
    fn a_small_change_is_a_small_delta() {
        let was = tile(2000);
        let text = b"[object]\r\n0\r\nSceneryobjects\\a\\house";
        let change = |f: &dyn Fn(&mut Vec<u8>)| { let mut b = was.clone(); f(&mut b); b };
        let cases = [
            change(&|_| {}),
            change(&|b| b[5_000] ^= 1),
            change(&|b| { b.splice(9_000..9_001, *b"12345"); }),
            change(&|b| { b.drain(20_000..20_090); }),
            change(&|b| { b.splice(0..0, text.iter().copied()); let n = b.len(); b[n - 400] ^= 7; b.push(3) }),
            change(&|b| { let moved: Vec<u8> = b.drain(1_000..9_000).collect(); b.splice(40_000..40_000, moved); }),
        ];
        for (i, now) in cases.iter().enumerate() {
            let d = make(&was, 7, now).unwrap();
            assert!(d.len() < 1_200, "{i}: {}", d.len());
            assert_eq!(of(&d), Some(7));
            assert_eq!(&put(&was, &d, 1 << 24).unwrap(), now, "{i}");
            // (onto other bytes: found out, never a wrong map)
            let mut other = was.clone();
            other[30] ^= 1;
            other[200_000] ^= 1;
            assert!(put(&other, &d, 1 << 24).is_none(), "{i}");
            assert!(put(&was, &d, 1_000).is_none());
            for cut in [3, 20, 27, d.len() - 1] { assert!(put(&was, &d[..cut], 1 << 24).is_none()) }
        }
    }

    #[test]
    fn another_part_altogether_goes_whole() {
        assert!(make(&[1; 5000], 1, &tile(50)).is_none());
        assert!(make(&[], 1, &tile(50)).is_none());
        assert_eq!(of(&tile(3)), None);
        let (d, empty) = (make(&tile(3), 1, &[]).unwrap(), Vec::new());
        assert_eq!(put(&tile(3), &d, 10), Some(empty));
    }
}
