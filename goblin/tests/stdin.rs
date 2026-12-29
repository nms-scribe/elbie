use elbie as _;
use std::io::Write as _;
use std::process::Command;
use std::process::Output;
use std::process::Stdio;

fn goblin(args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_goblin")).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn success(args: &[&str], input: &[u8]) -> String {
    let output = goblin(args, input);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn validate_keeps_the_first_word_and_appends_nonempty_lines() {
    let actual = success(&["validate", "--stdin", "--format", "csv", "mi"], "  bi \r\n\r\n /ɒ/ \nmi".as_bytes());
    let expected = success(&["validate", "--format", "csv", "mi", "bi", "ɒ", "mi"], b"");
    assert_eq!(actual, expected);
}

#[test]
fn transform_and_analyze_accept_lines() {
    let actual = success(&["transform", "--target", "plural", "--replace-word", "true", "--stdin"], b"mi\nbi\n");
    let expected = success(&["transform", "--target", "plural", "--replace-word", "true", "mi", "bi"], b"");
    assert_eq!(actual, expected);
    assert!(success(&["analyze", "--stdin"], b"mi\nbi\n").contains("total of 2 words analyzed"));
    assert!(success(&["help", "analyze"], b"").contains("--stdin"));
}

#[test]
fn csv_output_can_be_piped_into_another_command() {
    let csv = success(&["validate", "--format", "csv", "mi", "bi"], b"");
    let result = success(&["transform", "--target", "plural", "--replace-word", "true", "--file", "-"], csv.as_bytes());
    assert!(result.contains("/mibi/"));
    assert!(result.contains("/bibi/"));
}

#[test]
fn csv_from_stdin_preserves_lexicon_fields() {
    let actual = success(&["lexicon", "--spelling", "0", "--file", "-", "--format", "csv"], include_bytes!("../lexicons/elven-numbers-in-goblin.csv"));
    let expected = success(&["lexicon", "--spelling", "0", "--file", "lexicons/elven-numbers-in-goblin.csv", "--format", "csv"], b"");
    assert_eq!(actual, expected);
}

#[test]
fn stdin_cannot_be_consumed_twice() {
    for args in [["validate", "--stdin", "--file", "-"], ["validate", "--file=-", "--file", "-"]] {
        let output = goblin(&args, b"");
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("standard input"));
    }
}

#[test]
fn empty_input_and_read_errors_are_reported() {
    let empty = goblin(&["validate", "--stdin"], b" \r\n\n");
    assert!(!empty.status.success());
    assert!(String::from_utf8_lossy(&empty.stderr).contains("Please specify words to validate"));
    let invalid = goblin(&["validate", "--stdin"], b"mi\n\xff\n");
    assert!(!invalid.status.success());
    assert!(invalid.stdout.is_empty());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("standard input"));
}
