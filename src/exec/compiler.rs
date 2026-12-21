//! Which C compiler pp uses, and why a failed build may be the compiler's age, not the code.
//!
//! The course script is written for clang and uses C23 (`_BitInt`). gcc before 14 has no
//! `_BitInt` and answers with confusing follow-up errors. So: `PP_CC`; else gcc ≥ 14; else a
//! clang that really builds (on Windows, LLVM's clang targets MSVC and often cannot link);
//! else whatever gcc there is.

use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// First gcc major with `_BitInt`.
const GCC_BITINT: u32 = 14;

/// What `choose` may ask about the machine; real in `Machine`, fake in tests.
pub trait Probe {
    /// Major version of `gcc`, `None` when it is missing or unreadable.
    fn gcc_major(&self) -> Option<u32>;
    /// True when `clang` compiles and links a trivial program.
    fn clang_builds(&self) -> bool;
    /// True when `gcc --version` runs.
    fn gcc_runs(&self) -> bool;
}

/// `PP_CC` when set and not blank; else gcc ≥ 14; else a working clang; else gcc; else `None`.
pub fn choose(pp_cc: Option<&str>, probe: &dyn Probe) -> Option<String> {
    if let Some(cc) = pp_cc.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(cc.to_string());
    }
    if probe.gcc_major().is_some_and(|m| m >= GCC_BITINT) {
        return Some("gcc".into());
    }
    if probe.clang_builds() {
        return Some("clang".into());
    }
    probe.gcc_runs().then(|| "gcc".to_string())
}

/// The real machine.
struct Machine;

impl Probe for Machine {
    fn gcc_major(&self) -> Option<u32> {
        let text = version_line("gcc")?;
        label_from_version("gcc", &text)?.split_whitespace().nth(1)?.parse().ok()
    }
    fn clang_builds(&self) -> bool {
        runs("clang") && links_trivial("clang")
    }
    fn gcc_runs(&self) -> bool {
        runs("gcc")
    }
}

/// True when `<cc> --version` runs and succeeds.
pub fn runs(cc: &str) -> bool {
    Command::new(cc).arg("--version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

fn version_line(cc: &str) -> Option<String> {
    let out = Command::new(cc).arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).lines().next().map(str::to_string))?
}

/// Compile AND link `int main(void){return 0;}` with pp's flags in a temp dir.
fn links_trivial(cc: &str) -> bool {
    let dir = std::env::temp_dir().join(format!("pp-cc-probe-{}", std::process::id()));
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let (src, exe) = (dir.join("probe.c"), dir.join("probe.exe"));
    let ok = std::fs::write(&src, "int main(void){return 0;}\n").is_ok()
        && Command::new(cc)
            .args(super::GCC_FLAGS)
            .arg(&src)
            .arg("-o")
            .arg(&exe)
            .current_dir(&dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
        && exe.exists();
    let _ = std::fs::remove_dir_all(&dir);
    ok
}

/// The compiler for this process: decided once (probing starts processes). With no compiler
/// at all it is `gcc`, so the build fails with the usual "not found" message.
pub fn default_name() -> String {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| choose(std::env::var("PP_CC").ok().as_deref(), &Machine).unwrap_or_else(|| "gcc".into())).clone()
}

/// `gcc 13` / `clang 18` from the first line of `--version`; `None` when it cannot be read.
pub fn label(cc: &str) -> Option<String> {
    label_from_version(cc, &version_line(cc)?)
}

/// The label for one `--version` line, e.g. `gcc (GCC) 13.2.1 20240426` → `gcc 13`.
pub fn label_from_version(cc: &str, first_line: &str) -> Option<String> {
    let major = first_line
        .split_whitespace()
        .find(|t| t.starts_with(|c: char| c.is_ascii_digit()) && t.contains('.'))?
        .split('.')
        .next()?
        .to_string();
    let lower = first_line.to_lowercase();
    let name = if lower.contains("clang") {
        "clang".to_string()
    } else if lower.contains("gcc") || lower.contains("g++") {
        "gcc".to_string()
    } else {
        std::path::Path::new(cc).file_stem()?.to_string_lossy().into_owned()
    };
    Some(format!("{name} {major}"))
}

/// C23 words an older compiler does not know, with the gcc version that learned them.
const C23_WORDS: [(&str, u32); 5] = [("_BitInt", 14), ("constexpr", 13), ("nullptr", 13), ("typeof_unqual", 13), ("typeof", 13)];

/// The first C23 word the compiler failed on, with the gcc major that has it.
pub fn c23_gap(stderr: &str) -> Option<(&'static str, u32)> {
    const SHAPES: [&str; 3] = ["implicit declaration of function", "unknown type name", "undeclared"];
    stderr
        .lines()
        .filter(|l| SHAPES.iter().any(|s| l.contains(s)))
        .find_map(|l| C23_WORDS.iter().copied().find(|(w, _)| quoted(l, w)))
}

/// `word` inside quotes of any kind (gcc uses `'x'`, `‘x’` or `` `x' `` by locale).
fn quoted(line: &str, word: &str) -> bool {
    const QUOTES: [char; 5] = ['\'', '‘', '’', '"', '`'];
    line.match_indices(word).any(|(i, _)| {
        let before = line[..i].chars().next_back();
        let after = line[i + word.len()..].chars().next();
        before.is_some_and(|c| QUOTES.contains(&c)) && after.is_some_and(|c| QUOTES.contains(&c))
    })
}

/// The one line above the raw errors, when the compiler is too old for what the script uses.
pub fn c23_hint(stderr: &str, label: Option<&str>) -> Option<String> {
    let (word, gcc_from) = c23_gap(stderr)?;
    let who = label.map(|l| format!("Dein Compiler ({l})")).unwrap_or_else(|| "Dein Compiler".into());
    Some(format!("{who} kennt C23 `{word}` noch nicht · clang oder gcc ≥ {gcc_from} installieren"))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        gcc: Option<u32>,
        clang: bool,
    }
    impl Probe for Fake {
        fn gcc_major(&self) -> Option<u32> {
            self.gcc
        }
        fn clang_builds(&self) -> bool {
            self.clang
        }
        fn gcc_runs(&self) -> bool {
            self.gcc.is_some()
        }
    }
    fn pick(gcc: Option<u32>, clang: bool) -> Option<String> {
        choose(None, &Fake { gcc, clang })
    }

    #[test]
    fn pp_cc_wins_over_any_probe() {
        assert_eq!(choose(Some("tcc"), &Fake { gcc: Some(15), clang: true }).as_deref(), Some("tcc"));
        assert_eq!(choose(Some("  clang-18 "), &Fake { gcc: None, clang: false }).as_deref(), Some("clang-18"));
        assert_eq!(choose(Some("   "), &Fake { gcc: Some(15), clang: true }).as_deref(), Some("gcc"), "blank PP_CC counts as unset");
    }

    #[test]
    fn modern_gcc_wins_over_clang() {
        assert_eq!(pick(Some(15), true).as_deref(), Some("gcc"));
        assert_eq!(pick(Some(14), false).as_deref(), Some("gcc"));
    }

    #[test]
    fn old_gcc_yields_to_a_clang_that_builds() {
        assert_eq!(pick(Some(13), true).as_deref(), Some("clang"));
        assert_eq!(pick(None, true).as_deref(), Some("clang"));
    }

    #[test]
    fn clang_that_cannot_link_is_ignored() {
        assert_eq!(pick(Some(13), false).as_deref(), Some("gcc"));
    }

    #[test]
    fn no_compiler_gives_none() {
        assert_eq!(pick(None, false), None);
    }

    #[test]
    fn this_machine_picks_a_compiler_that_builds() {
        // Real probe: whatever is chosen must compile and link the trivial program.
        if let Some(cc) = choose(None, &Machine) {
            assert!(links_trivial(&cc), "{cc} was chosen but cannot build");
        }
    }

    /// Captured from Cygwin gcc 13.2 on the course's `_BitInt(4)` example.
    const GCC13: &str = "bi.c: In function 'main':
bi.c:2:12: warning: implicit declaration of function '_BitInt' [-Wimplicit-function-declaration]
    2 |     signed _BitInt(4) b = 7;
      |            ^~~~~~~
bi.c:2:19: error: expected ';' before 'b'
bi.c:3:5: error: 'b' undeclared (first use in this function)
";

    #[test]
    fn the_real_gcc13_message_is_recognised() {
        assert_eq!(c23_gap(GCC13), Some(("_BitInt", 14)));
        assert_eq!(
            c23_hint(GCC13, Some("gcc 13")).as_deref(),
            Some("Dein Compiler (gcc 13) kennt C23 `_BitInt` noch nicht · clang oder gcc ≥ 14 installieren")
        );
        assert!(c23_hint(GCC13, None).unwrap().starts_with("Dein Compiler kennt"));
        let one = "bi.c:2:12: warning: implicit declaration of function '_BitInt' [-Wimplicit-function-declaration]";
        assert_eq!(c23_gap(one), Some(("_BitInt", 14)));
    }

    #[test]
    fn other_spellings_and_words() {
        assert_eq!(c23_gap("p.c:1:1: error: unknown type name '_BitInt'"), Some(("_BitInt", 14)));
        assert_eq!(c23_gap("p.c:1:1: error: unknown type name ‘_BitInt’"), Some(("_BitInt", 14)));
        assert_eq!(c23_gap("p.c:3:9: error: 'nullptr' undeclared (first use in this function)"), Some(("nullptr", 13)));
        assert_eq!(c23_gap("p.c:3:9: error: unknown type name 'constexpr'"), Some(("constexpr", 13)));
        assert_eq!(c23_gap("p.c:3:9: warning: implicit declaration of function 'typeof'"), Some(("typeof", 13)));
    }

    #[test]
    fn ordinary_mistakes_get_no_hint() {
        assert_eq!(c23_gap("p.c:8:9: error: 'a' undeclared (first use in this function)"), None);
        assert_eq!(c23_gap("p.c:8:9: error: 'my_nullptr_x' undeclared"), None);
        assert_eq!(c23_gap("p.c:8:9: error: unknown type name 'typeofx'"), None);
        assert_eq!(c23_gap("p.c:2:1: note: _BitInt appears in a comment"), None);
        assert_eq!(c23_hint("", Some("gcc 13")), None);
    }

    #[test]
    fn version_lines_become_labels() {
        assert_eq!(label_from_version("gcc", "gcc (GCC) 13.2.1 20240426").as_deref(), Some("gcc 13"));
        assert_eq!(label_from_version("clang", "clang version 18.1.8 (https://x)").as_deref(), Some("clang 18"));
        assert_eq!(label_from_version("clang", "Apple clang version 15.0.0 (clang-1500)").as_deref(), Some("clang 15"));
        assert_eq!(label_from_version("cc", "weird tool"), None);
    }
}
