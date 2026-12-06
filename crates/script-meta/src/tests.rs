use super::*;

fn label(s: &str) -> Option<Label> {
    Some(Label(vec![(String::new(), s.to_string())]))
}

#[test]
fn a_formula_says_what_it_is() {
    let src = r#"
/// Prose the INFO description wins over.
const INFO = #{
    id: "5b0f8c1e-2d3a-4b5c-8d9e-0f1a2b3c4d5e",
    name: "spiral",
    title: #{ en: "Spiral", "zh-CN": "螺旋" },
    description: "Turns.",
    authors: ["Ana", "Bo"],
    center: complex(-0.5, 0.0),
    maxiter: 128,
};
const PARAMS = #{ power: #{ value: 2.0, min: -10.0, max: 10.0 } };
fn start(pixel, p, ctx) { #{ z: pixel } }
fn step(s, p, ctx) { let w = #{ a: "}" }; s }
fn escaped(s, p, ctx) { false }
"#;
    let m = read(src).unwrap();
    assert_eq!(m.kind, Some(Kind::Formula));
    assert_eq!(m.id.as_deref(), Some("5b0f8c1e-2d3a-4b5c-8d9e-0f1a2b3c4d5e"));
    assert_eq!(m.name.as_deref(), Some("spiral"));
    let title = m.title.unwrap();
    assert_eq!((title.resolve_in("en"), title.resolve_in("zh-CN"), title.resolve_in("fr")), ("Spiral".into(), "螺旋".into(), "Spiral".into()));
    assert_eq!(m.description, label("Turns."));
    assert_eq!(m.authors, ["Ana", "Bo"]);
    assert_eq!(m.functions, ["start", "step", "escaped"]);
    let info = m.info.unwrap();
    assert_eq!(info.get("center"), Some(&Value::Other), "an expression is not metadata");
    assert_eq!(info.get("maxiter"), Some(&Value::Num("128".into())));
}

#[test]
fn the_doc_block_stands_in_for_what_info_leaves_out() {
    let src = "\n/// Bends the plane\n/// gently.\n///\n/// # Authors\n/// - Cy\nconst INFO = #{ title: \"Bend\", author: \"\" };\nfn variation(z, p) { z }\n";
    let m = read(src).unwrap();
    assert_eq!(m.kind, Some(Kind::Variation));
    assert_eq!(m.description, label("Bends the plane gently."));
    assert_eq!(m.authors, ["Cy"]);
    // INFO.author wins over the block, as one name.
    let m = read("/// x\n/// # Authors\n/// - Cy\nconst INFO = #{ author: \"Di\" };\nfn effect(c, p) { c }").unwrap();
    assert_eq!((m.kind, m.authors), (Some(Kind::Effect), vec!["Di".to_string()]));
}

#[test]
fn a_cpu_script_says_it_in_its_call_and_header() {
    let src = "// Random Palette\n//\n// Makes a palette.\n//\n// HOW IT WORKS\n// Picks hues.\nscript(\"Random Palette\", \"gen\", [\"norng\", \"palette\"]);\nlet x = 1;\nfn step(a) { a }\n";
    let m = read(src).unwrap();
    assert_eq!(m.kind, Some(Kind::Generator), "the call decides, not `fn step`");
    assert_eq!(m.title, label("Random Palette"));
    assert_eq!(m.flags, ["norng", "palette"]);
    assert_eq!(m.description, label("Makes a palette.\n\nHOW IT WORKS\nPicks hues."));
    // An INFO of its own wins over the call's name.
    let m = read("const INFO = #{ title: \"Better\", name: \"rp\" };\nscript(\"Random Palette\", \"modifier\");").unwrap();
    assert_eq!((m.kind, m.title, m.name.as_deref()), (Some(Kind::Modifier), label("Better"), Some("rp")));
}

#[test]
fn a_track_is_known_by_its_targets_and_value() {
    let m = read("const INFO = #{ title: \"Spin\" };\nconst TARGETS = #{ rotation: \"add\" };\nfn start(p) { 0 }\nfn step(s, t, p) { s }\nfn value(s, t, p) { s }").unwrap();
    assert_eq!(m.kind, Some(Kind::Track));
    assert_eq!(read("fn start(p) { 0 }\nfn step(s, t, p) { s }").unwrap().kind, Some(Kind::Formula));
}

#[test]
fn only_the_top_level_counts() {
    // An INFO or a function inside a block is not the script's.
    let m = read("if true { const INFO = #{ title: \"No\" }; }\nfn outer() { let f = 1; }\nconst INFO = #{ title: \"Yes\" };").unwrap();
    assert_eq!(m.title, label("Yes"));
    assert_eq!(m.functions, ["outer"]);
    // The first INFO is the one.
    assert_eq!(read("const INFO = #{ title: \"A\" };\nconst INFO = #{ title: \"B\" };").unwrap().title, label("A"));
    // A string's or comment's braces and keywords are text.
    let m = read("const S = \"fn finish( {\"; // fn finish(\n/* fn finish( */ fn step(s) { s }").unwrap();
    assert_eq!(m.kind, Some(Kind::Formula));
}

#[test]
fn values_as_written() {
    let m = read("const INFO = #{ a: -1.5, b: [1, \"x\", [true]], c: #{ \"k-1\": 2 }, d: 1 + 2, e: \"a\" + \"b\", f: `t`, g: `${1}`, };").unwrap();
    let info = m.info.unwrap();
    assert_eq!(info.get("a"), Some(&Value::Num("-1.5".into())));
    assert_eq!(info.get("b"), Some(&Value::List(vec![Value::Num("1".into()), Value::Str("x".into()), Value::List(vec![Value::Bool(true)])])));
    assert_eq!(info.get("c"), Some(&Value::Map(vec![("k-1".into(), Value::Num("2".into()))])));
    assert_eq!(info.get("d"), Some(&Value::Other));
    assert_eq!(info.get("e"), Some(&Value::Other), "a concatenation is an expression");
    assert_eq!(info.get("f"), Some(&Value::Str("t".into())));
    assert_eq!(info.get("g"), Some(&Value::Other));
}

#[test]
fn what_it_cannot_read_is_refused() {
    assert!(matches!(read("const INFO = #{ title: \"open"), Err(Problem::Unterminated { .. })));
    assert!(matches!(read("fn f() { (]"), Err(Problem::Unbalanced { .. })));
    assert!(matches!(read("fn f() {"), Err(Problem::Unbalanced { .. })));
    let deep = format!("let x = {}1{};", "[".repeat(10_000), "]".repeat(10_000));
    assert!(matches!(read(&deep), Err(Problem::TooDeep { .. })), "no stack to overflow: refused at a fixed depth");
    let deep_info = format!("const INFO = #{{ a: {}1{} }};", "[".repeat(10_000), "]".repeat(10_000));
    assert!(matches!(read(&deep_info), Err(Problem::TooDeep { .. })));
    assert_eq!(read(&"x".repeat(MAX_SOURCE + 1)), Err(Problem::TooLong));
}

/// A tiny xorshift: random sources without a dependency.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Whatever it is given, the reader answers -- a `Meta` or a `Problem`
/// -- and never panics: random text from Rhai's own alphabet, and real
/// sources cut and spliced at random.
#[test]
fn it_answers_whatever_it_is_given() {
    let alphabet: Vec<char> = "#{}[]()\"'`$/*\\\n ,:;=-+.0123456789abcefinostxINFOTARGETS_→螺".chars().collect();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..300_000 {
        let n = rng.below(200);
        let s: String = (0..n).map(|_| alphabet[rng.below(alphabet.len())]).collect();
        let _ = read(&s);
        edit_at_random(&s, &mut rng);
    }
    let seeds = [
        "const INFO = #{ id: \"x\", title: #{ en: \"A\" }, authors: [\"a\"] };\nfn step(s, p, ctx) { `${s}` }\nfn escaped(s, p, ctx) { false }",
        "// T\n//\n// S.\nscript(\"T\", \"modifier\", [\"norng\"]);\nfn f(a) { /* } */ a }",
        "const TARGETS = #{ zoom: \"set\" };\nfn value(s, t, p) { s }",
    ];
    for seed in seeds {
        let chars: Vec<char> = seed.chars().collect();
        for _ in 0..50_000 {
            let (a, b) = (rng.below(chars.len()), rng.below(chars.len()));
            let (lo, hi) = (a.min(b), a.max(b));
            let mut cut: Vec<char> = chars[..lo].to_vec();
            cut.extend(&chars[hi..]);
            let at = rng.below(cut.len() + 1);
            cut.insert(at, alphabet[rng.below(alphabet.len())]);
            let s: String = cut.iter().collect();
            let _ = read(&s);
            edit_at_random(&s, &mut rng);
        }
    }
}

/// An `INFO` edit on whatever the fuzz made: an answer, never a panic
/// (it slices the source by the tokens' byte offsets).
fn edit_at_random(s: &str, rng: &mut Rng) {
    let fields = ["title", "name", "id", "authors", "description"];
    let field = fields[rng.below(fields.len())];
    let value = match rng.below(4) {
        0 => None,
        1 => Some(InfoValue::List(vec!["A \"b\"".into(), "螺".into()])),
        2 => Some(InfoValue::Locales(vec![("en".into(), "E".into()), ("zh-CN".into(), "螺旋".into())])),
        _ => Some(InfoValue::Str("x
y".into())),
    };
    if let Ok(out) = set_info(s, field, value.as_ref()) {
        // What it wrote reads back as asked (`set_info` checked it).
        let got = read(&out).ok().and_then(|m| m.info).and_then(|i| i.get(field).cloned());
        let want = value.as_ref().map(|v| match v {
            InfoValue::Str(x) => Value::Str(x.clone()),
            InfoValue::List(items) => Value::List(items.iter().cloned().map(Value::Str).collect()),
            InfoValue::Locales(e) => Value::Map(e.iter().map(|(k, v)| (k.clone(), Value::Str(v.clone()))).collect()),
        });
        if out != s {
            assert_eq!(got, want, "{s:?} -> {out:?}");
        }
    }
}
