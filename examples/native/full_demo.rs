//! Blitz v0.8.0 native showcase (zero manual .free(), full RAII Drop):
//! Run directly:   blitz --fast examples/native/full_demo.rs
//! Run unit tests: blitz test examples/native/full_demo.rs

trait Describe {
    fn tag(&self) -> &str;
    fn score(&self) -> i32;
}

#[derive(Clone, Copy, PartialEq)]
struct Task {
    name: &str,
    points: i32,
}

impl Describe for Task {
    fn tag(&self) -> &str { self.name }
    fn score(&self) -> i32 { self.points }
}

fn eval(item: &impl Describe, bonus: i32) -> i32 {
    item.score() + bonus
}

fn apply<F>(f: F, x: i32) -> i32 {
    f(x)
}

fn classify(cmd: &str) -> Option<i32> {
    match cmd {
        "fast" => Option::Some(10),
        "turbo" => Option::Some(25),
        _ => Option::<i32>::None,
    }
}

fn boost_score(cmd: &str) -> Option<i32> {
    let base = classify(cmd)?;
    Option::Some(base * 2)
}

#[test]
fn test_v08_collections_raii_and_try() {
    let mut v = vec![1i32, 2i32, 3i32, 4i32];
    v[0] = 10;
    let mut sum = 0;
    for x in &v { sum += x; }
    assert_eq!(sum, 19);

    let mut scores: HashMap<&str, i32> = HashMap::new();
    scores.insert("blitz", 100);
    assert_eq!(scores.get("blitz").unwrap_or(0), 100);

    let s = format!("score={}", boost_score("turbo").unwrap_or(0));
    assert_eq!(s.as_str(), "score=50");

    let t = Task { name: "build", points: 17 };
    assert_eq!(t, t.clone());
    assert_eq!(eval(&t, 8), 25);
}

fn main() -> i32 {
    let mut items = vec![10i32, 20i32, 30i32];
    items.push(40);
    let mut total = 0;
    for x in &items {
        total += x;
    }

    let boost = boost_score("turbo").unwrap_or(0);
    let adjusted = apply(move |x: i32| x + boost, total);

    let mut counts: HashMap<&str, i32> = HashMap::new();
    counts.insert("release", 12);
    let t = Task { name: "release", points: counts.get("release").unwrap_or(0) };
    let banner = format!("Blitz v0.8 native demo | task={} | score={} | adjusted={}", t.tag(), eval(&t, 5), adjusted);
    println!("{}", banner);
    0
}
