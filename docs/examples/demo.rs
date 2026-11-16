// Comet kisitli Rust sozdizimi demosu.
//
// Bu dosya dogrudan rustc ile derlenmez; `#[comet::...]` attribute'lari
// Comet on yuzu tarafindan okunur. Gelecekte ayni attribute'lari kabul eden
// bir proc-macro crate'i ile rustc yoluna baglanabilir.

struct Point {
    x: i32,
    y: i32,
}

pub fn addU8(a: u8, b: u8) -> u8 {
    a + b
}

#[comet::refine(0, 100)]
pub fn dbl(x: i32) -> i32 {
    let t = x + x;
    return t;
}

#[comet::wrap]
pub fn mulWrap(a: i32, b: i32) -> i32 {
    a * b
}

fn step(acc: i32, i: i32) -> i32 {
    (acc ^ i) + i
}

pub fn loopSum(n: i32) -> i32 {
    let mut acc = 0;
    for i in 0..n {
        acc = step(acc, i);
    }
    return acc;
}

pub fn sumU8(a: &[u8]) -> i32 {
    let mut s = 0;
    for i in 0..a.len() {
        s = s + (a[i] as i32);
    }
    return s;
}

#[comet::trusted]
pub fn sumPoints(a: &[Point]) -> i32 {
    let mut s = 0;
    for i in 0..a.len() {
        let p = a[i];
        s = s + p.x + p.y;
    }
    return s;
}

#[comet::wrap]
pub fn makePoint(x: i32, y: i32) -> Point {
    Point { x: x, y: y }
}

pub fn readU8(a: &[u8], i: u32) -> u8 {
    if i < a.len() && i >= 0 {
        return a[i];
    }
    return 0;
}

pub fn skipFive(n: u32) -> u32 {
    let mut i = 0u32;
    let mut s = 0u32;
    while i < n {
        i += 1;
        if i == 5 {
            continue;
        }
        if i > 10 {
            break;
        }
        s += i;
    }
    return s;
}

pub fn divRem(a: i32, b: i32) -> i32 {
    a / b + a % b
}

pub fn between(x: u32, lo: u32, hi: u32) -> bool {
    !(x < lo || x > hi)
}
