use crate::cli_functions::OrthographyIndex;
use crate::cli_functions::TransformationOption;
use crate::cli_functions::ValidateOption;
use crate::cli_functions::analyze_words;
use crate::cli_functions::format_lexicon;
use crate::cli_functions::generate_words;
use crate::cli_functions::show_phonemes;
use crate::cli_functions::show_spelling;
use crate::cli_functions::transform_words;
use crate::cli_functions::validate_words;
use crate::errors::ElbieError;
use crate::family::Family;
use crate::format::Format;
use crate::language::Language;
use crate::lexicon::LexiconStyle;
use crate::word_table::WordTable;
use core::convert::identity;
use core::error::Error;
use gumdrop::Options;
use std::env;
use std::ffi::OsStr;
use std::io;
use std::io::Write;
use std::io::stdout;
use std::path::Path;
use std::process;

// Gumdrop kind of makes showing usage difficult. The only way it works is if you have a --help flag on each command, and then only if it's discovered in `parse_args_or_exit`. And I'm not calling that because I want to be able to supply my own arguments. I would prefer to have a help command that takes an optional command name parameter anyway.
fn show_usage<Command: Options>(program: &str, selected_command: Option<&str>, output: &mut impl Write) -> Result<(), io::Error> {
    let sub_commands = Command::command_list();
    match (selected_command, sub_commands) {
        (None, None) => writeln!(output, "usage: {program} [ARGUMENTS]")?,
        (None, Some(_)) => writeln!(output, "usage: {program} [ARGUMENTS] [COMMAND]")?,
        (Some(subcommand), None) => writeln!(output, "usage: {program} {subcommand} [ARGUMENTS]")?,
        (Some(subcommand), Some(_)) => writeln!(output, "usage: {program} {subcommand} [ARGUMENTS] [COMMAND]")?
    }
    writeln!(output)?;
    // FUTURE: It would be nice to have some way to control this formatting as well.
    // FUTURE: Also, to be able to tell if the Options have positional, required, or optional arguments so I can change the usage header above.
    writeln!(output, "{}", Command::usage())?;
    writeln!(output,)?;
    if let Some(commands) = sub_commands {
        writeln!(output, "Available commands:")?;
        writeln!(output, "{commands}")?
    }
    Ok(())
}

trait DoIt {
    fn doit<FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(&self, family: FamilyCreator, language: Option<String>, output: &mut impl Write) -> Result<bool, Box<dyn Error>>;
}

fn read_words(words: &[String], files: &[String], read_stdin: bool) -> Result<WordTable, Box<dyn Error>> {
    let stdin_count = usize::from(read_stdin) + files.iter().filter(|file| file.as_str() == "-").count();
    if stdin_count > 1 {
        return Err("Specify standard input only once, using either --stdin or --file -.".into());
    }

    let mut table = WordTable::default();
    table.add_words(words);
    if read_stdin {
        table.add_lines(io::stdin().lock()).map_err(|err| format!("Error reading standard input: {err}"))?;
    }
    for file in files {
        let data = if file == "-" {
            WordTable::read_csv(io::stdin().lock())?
        } else {
            WordTable::read(file)?
        };
        table.combine_with(data);
    }
    Ok(table)
}

#[derive(Options)]
/// Generates words for a language. Options allow specifying the count and the output format.
pub struct GenerateWords {
    #[options(default = "1")]
    /// The number of words to generate.
    count: usize,

    #[options(default = "plain")]
    #[options(no_short)]
    /// Changes the format of grid output. Values include "plain", "terminal", "markdown", "html", "json", and "csv".
    format: Format,

    #[options(no_short)]
    /// Turns off column and row spanning in headers of grid output.
    no_spans: bool
}

impl DoIt for GenerateWords {
    fn doit<FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(&self, family: FamilyCreator, language: Option<String>, output: &mut impl Write) -> Result<bool, Box<dyn Error>> {
        let grid_style = if self.no_spans {
            &self.format.with_no_spans()
        } else {
            &self.format
        };

        let mut family = family()?;

        family.load_language_or_default(language.as_deref())?;

        let language = family.get_language_or_default(language.as_deref())?;

        generate_words(Some(grid_style), language, self.count, output)?;

        Ok(true)
    }
}

#[derive(Options)]
/// Validate a list of words for a language, verifying that it would be possible to generate them. Pass a list of words to process at the end of the command. Options allow getting more detail about the validation. When validating from a file, the file should be in CSV format, with a header indicating field names. If there is more than one field, the one named "word" will be used.
pub struct ValidateWords {
    #[options(no_short)]
    /// Traces the validation through all branches and patterns
    trace: bool,

    #[options(no_short)]
    /// On success, traces the validation through only successful branches and patterns
    explain: bool,

    #[options(default = "plain")]
    #[options(no_short)]
    /// Changes the format of grid output. Values include "plain", "terminal", "markdown", "html", "json", and "csv".
    format: Format,

    /// Read CSV with a header. Use '-' for standard input. Repeat to merge files.
    file: Vec<String>,

    #[options(no_short)]
    /// Read one word per nonempty line from standard input, after positional words and before CSV files.
    stdin: bool,

    #[options(free)]
    /// Words to validate
    words: Vec<String>
}

impl DoIt for ValidateWords {
    fn doit<FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(&self, family: FamilyCreator, language: Option<String>, output: &mut impl Write) -> Result<bool, Box<dyn Error>> {
        let mut family = family()?;

        family.load_language_or_default(language.as_deref())?;

        let language = family.get_language_or_default(language.as_deref())?;

        let word_data = read_words(&self.words, &self.file, self.stdin)?;

        if word_data.is_empty() {
            return Err("Please specify words to validate.".into());
        }

        validate_words(language,
                       word_data,
                       &match (self.explain, self.trace) {
                           (true, true) => ValidateOption::ExplainAndTrace,
                           (true, false) => ValidateOption::Explain,
                           (false, true) => ValidateOption::Trace,
                           (false, false) => ValidateOption::Simple
                       },
                       &self.format,
                       output)?;

        // the above returns an error instead of a bool if invalid words are found, because this tool is intended onlyt to validate.
        Ok(true)
    }
}

#[derive(Options)]
/// Prints out tables of phonemes for a language. Options allow limiting to one table, and controlling the output format.
pub struct ShowPhonemes {
    #[options(no_short)]
    /// A specific phoneme table to show. If not specified all tables will be shown.
    table: Option<String>,

    #[options(default = "terminal")]
    #[options(no_short)]
    /// Changes the format of grid output. Values include "plain", "terminal", "markdown", "html", "json", and "csv".
    format: Format,

    #[options(no_short)]
    /// Turns off column and row spanning in headers of grid output.
    no_spans: bool
}

impl DoIt for ShowPhonemes {
    fn doit<FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(&self, family: FamilyCreator, language: Option<String>, output: &mut impl Write) -> Result<bool, Box<dyn Error>> {
        let grid_style = if self.no_spans {
            &self.format.with_no_spans()
        } else {
            &self.format
        };

        let mut family = family()?;

        family.load_language_or_default(language.as_deref())?;

        let language = family.get_language_or_default(language.as_deref())?;

        show_phonemes(Some(grid_style), language, self.table.as_ref(), output)?;

        Ok(true)
    }
}

#[derive(Options)]
/// Prints out a table of orthographies for a language. Options include controlling the output format and breaking the table into extra columns.
pub struct ShowSpelling {
    #[options(no_short)]
    #[options(default = "1")]
    /// If more than 1, breaks table and splits it across the specified number of column groups for easier formatting.
    columns: usize,

    #[options(default = "terminal")]
    #[options(no_short)]
    /// Changes the format of grid output. Values include "plain", "terminal", "markdown", "html", "json", and "csv".
    format: Format,

    #[options(no_short)]
    /// Turns off column and row spanning in headers of grid output.
    no_spans: bool
}

impl DoIt for ShowSpelling {
    fn doit<FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(&self, family: FamilyCreator, language: Option<String>, output: &mut impl Write) -> Result<bool, Box<dyn Error>> {
        let grid_style = if self.no_spans {
            &self.format.with_no_spans()
        } else {
            &self.format
        };

        let mut family = family()?;

        family.load_language_or_default(language.as_deref())?;

        let language = family.get_language_or_default(language.as_deref())?;

        show_spelling(Some(grid_style), language, self.columns, output)?;

        Ok(true)
    }
}

#[derive(Options)]
/// Loads a lexicon of words in CSV format for a language, expecting legal phonemes, and prints out a formatted listing. Requires a file name to load and an orthography index to spell the main entries. Options allow controlling the output format and style. The format specifies the markup format for the output. The style specifies whether a list or a table is required. The input CSV must have a "word" column containing the phonetic transcription of the word, and a "definition" column containing arbitrary text.
pub struct FormatLexicon {
    #[options(required)]
    /// Read CSV with a header. Use '-' for standard input. Repeat to merge files.
    file: Vec<String>,

    #[options(required)]
    /// Orthography index (0-based) to use for generating main entries.
    // TODO: Should be able to support multiple spellings as with transformation.
    spelling: usize,

    /// Changes the format of output. Values include "plain", "terminal", "markdown", "html", "json", and "csv". "plain" and "terminal" have the same output when `--style` is "list".
    #[options(default = "plain")]
    #[options(no_short)]
    format: Format,

    /// Changes the style of the output. Values are "table" or "list". This has no effect on CSV or JSON format.
    #[options(default = "list")]
    #[options(no_short)]
    style: LexiconStyle,

    #[options(no_short)]
    /// Turns off column and row spanning in headers of grid output.
    no_spans: bool
}

impl DoIt for FormatLexicon {
    fn doit<FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(&self, family: FamilyCreator, language: Option<String>, output: &mut impl Write) -> Result<bool, Box<dyn Error>> {
        let grid_style = if self.no_spans {
            &self.format.with_no_spans()
        } else {
            &self.format
        };

        let mut family = family()?;

        family.load_language_or_default(language.as_deref())?;

        let language = family.get_language_or_default(language.as_deref())?;

        let word_data = read_words(&[], &self.file, false)?;

        format_lexicon(grid_style, &self.style, language, &word_data, self.spelling, output)?;

        Ok(true)
    }
}

#[derive(Options)]
/// Transforms words from a source language to another. Options allow for control of validating the words after transformation. When transforming from a file, the file should be in CSV format, with a header indicating field names. If there is more than one field, the one named "word" will be used.
pub struct Transform {
    #[options(required)]
    /// The target transformation. Used to lookup the transformation even if dont_validate is true.
    target: String,

    #[options(no_short)]
    /// Requests that the words not be validated after transformation.
    dont_validate: bool,

    #[options(no_short, required)]
    /// If the transformation is not a set, and `true` is passed to this option, then the transformation will be output as the word, and the original will be in a separate column. This option is required as legacy behavior doing this automatically without an option. Eventually, this will default to false and the option will no longer be required.
    replace_word: Option<bool>,

    #[options(no_short)]
    /// Traces the validation through all phonotactic branches
    trace: bool,

    #[options(no_short)]
    /// Provides detailed explanation of valid phonemes on success.
    explain: bool,

    #[options(default = "plain")]
    #[options(no_short)]
    /// Changes the format of grid output. Values include "plain", "terminal", "markdown", "html", "json", and "csv".
    format: Format,

    /// Read CSV with a header. Use '-' for standard input. Repeat to merge files.
    file: Vec<String>,

    #[options(no_short)]
    /// Read one word per nonempty line from standard input, after positional words and before CSV files.
    stdin: bool,

    /// Also emit trasncriptions in the following orthography index (multiple orthographies can be included, specify "all" to show all orthographies)
    #[options(no_short)]
    spelling: Vec<OrthographyIndex>,

    #[options(free)]
    /// Words to validate
    words: Vec<String>
}

impl DoIt for Transform {
    fn doit<FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(&self, family: FamilyCreator, language: Option<String>, output: &mut impl Write) -> Result<bool, Box<dyn Error>> {
        let mut family = family()?;

        let source_language = language.or_else(|| family.default_language_name().map(ToOwned::to_owned)).ok_or(ElbieError::NoDefaultLanguage)?;

        // in theory the transformation should take care of loading any languages it needs to get phonemes from. If it doesn't, they'll get an error pretty quickly.
        family.load_transformation(&source_language, &self.target)?;

        let source_language = family.get_language(&source_language)?;

        let transformations = family.get_transformations(source_language.name(), &self.target, !self.dont_validate)?;

        let word_data = read_words(&self.words, &self.file, self.stdin)?;

        if word_data.is_empty() {
            return Err("Please specify words to transform.".into());
        }

        if transform_words(source_language,
                           &transformations,
                           word_data,
                           self.replace_word.is_some_and(identity),
                           &self.spelling,
                           &match (self.explain, self.trace) {
                               (true, true) => TransformationOption::ExplainAndTrace,
                               (true, false) => TransformationOption::Explain,
                               (false, true) => TransformationOption::Trace,
                               (false, false) => TransformationOption::Simple
                           },
                           &self.format,
                           output)?
        {
            Ok(true)
        } else {
            // return false so we generate a non-zero exit code
            Ok(false)
        }
    }
}

#[derive(Options)]
/// Print the languages and transformations available in the tool.
#[expect(clippy::empty_structs_with_brackets, reason = "Options won't derive a unit struct")]
pub struct ShowInformation {}

impl DoIt for ShowInformation {
    fn doit<FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(&self, family: FamilyCreator, _: Option<String>, output: &mut impl Write) -> Result<bool, Box<dyn Error>> {
        let family = family()?;

        let mut languages = family.language_keys();
        if !languages.is_empty() {
            languages.sort();
            let default = if languages.len() > 1 {
                family.default_language_name()
            } else {
                // we might have a default name, but there's no reason to mark anything as default if there's only one.
                None
            };
            if default.is_some() {
                writeln!(output, "LANGUAGES: (* = default)")?
            } else {
                writeln!(output, "LANGUAGES:")?;
            }
            for language in &languages {
                if Some(language.as_str()) == default {
                    writeln!(output, "{language} *")?
                } else {
                    writeln!(output, "{language}")?
                }
            }
        }

        let mut transformations = family.transformation_keys();
        if !transformations.is_empty() {
            transformations.sort();
            if !languages.is_empty() {
                // need a space
                writeln!(output)?;
            }
            writeln!(output, "TRANSFORMATIONS:")?;
            for (from, to) in transformations {
                writeln!(output, "{from} 🡺 {to}")?;
                if let Some(list) = family.transformation_set_contents(&from, &to)? {
                    writeln!(output, "  set of {}", list.join(", "))?
                }
            }
        }

        Ok(true)
    }
}

#[derive(Options)]
/// Analyze the phoneme patterns in a list of words. This analysis will provide information about clusters of similar phonemes (such as Consonants and Vowels), as well as provide stats on what classes of phonemes appear after each other. Configuration of set names that define the classes is built in code, but a default configuration based on consonants, vowels and the phoneme tables in the language can also be used. Output is a free-form list of tree-based data, it's not a table so it can't be formatted.
pub struct Analyze {
    /// Read CSV with a header. Use '-' for standard input. Repeat to merge files.
    file: Vec<String>,

    #[options(no_short)]
    /// Read one word per nonempty line from standard input, after positional words and before CSV files.
    stdin: bool,

    #[options(free)]
    /// Words to analyze
    words: Vec<String>
}

impl DoIt for Analyze {
    fn doit<FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(&self, family: FamilyCreator, language: Option<String>, output: &mut impl Write) -> Result<bool, Box<dyn Error>> {
        let mut family = family()?;

        let source_language = language.or_else(|| family.default_language_name().map(ToOwned::to_owned)).ok_or(ElbieError::NoDefaultLanguage)?;

        family.load_language(&source_language)?;

        let source_language = family.get_language(&source_language)?;

        let word_data = read_words(&self.words, &self.file, self.stdin)?;

        if word_data.is_empty() {
            return Err("Please specify words to analyze.".into());
        }

        analyze_words(source_language, &word_data, output)?;

        Ok(true)
    }
}

#[derive(Options)]
/// Print out this information. Use 'help COMMAND' to get help on a specific command.
pub struct FamilyShowUsage {
    #[options(free)]
    /// A command to display specific help for
    command: Option<String>
}

impl DoIt for FamilyShowUsage {
    fn doit<FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(&self, _: FamilyCreator, _: Option<String>, output: &mut impl Write) -> Result<bool, Box<dyn Error>> {
        let exe_name = env::current_exe().ok().as_deref().and_then(Path::file_name).map(OsStr::display).as_ref().map(ToString::to_string);
        let program = exe_name.as_deref().unwrap_or("elbie");

        let selected_command = self.command.as_deref();
        if let Some(command) = selected_command {
            match command {
                "generate" => show_usage::<GenerateWords>(program, Some(command), output)?,
                "validate" => show_usage::<ValidateWords>(program, Some(command), output)?,
                "phonemes" => show_usage::<ShowPhonemes>(program, Some(command), output)?,
                "spelling" => show_usage::<ShowSpelling>(program, Some(command), output)?,
                "lexicon" => show_usage::<FormatLexicon>(program, Some(command), output)?,
                "transform" => show_usage::<Transform>(program, Some(command), output)?,
                "analyze" => show_usage::<Analyze>(program, Some(command), output)?,
                "information" => show_usage::<ShowInformation>(program, Some(command), output)?,
                "help" => show_usage::<Self>(program, Some(command), output)?,
                command => {
                    eprintln!("Unknown command '{command}'");
                    eprintln!();
                    show_usage::<FamilyArguments>(program, None, output)?;
                    return Ok(false);
                }
            }
        } else {
            show_usage::<FamilyArguments>(program, None, output)?;
        }

        Ok(true)
    }
}

#[derive(Options)]
pub enum FamilyCommand {
    /// Generates a words for a language.
    Generate(GenerateWords),
    /// Validate a list of words for a language, verifying that it would be possible to generate them.
    Validate(ValidateWords),
    /// Prints out tables of phonemes for a language.
    Phonemes(ShowPhonemes),
    /// Prints out a table of orthographies for a language.
    Spelling(ShowSpelling),
    /// Loads a lexicon of words in CSV format for a language, validates them and prints out a formatted listing.
    Lexicon(FormatLexicon),
    /// Transforms words from a source language to another.
    Transform(Transform),
    /// Print the information about the available languages.
    Information(ShowInformation),
    /// Run analysis on word inpuy to help you build phonotactics
    Analyze(Analyze),
    /// Print out this information. Use 'help COMMAND' to get help on a specific command.
    Help(FamilyShowUsage)
}

impl Default for FamilyCommand {
    fn default() -> Self {
        Self::Help(FamilyShowUsage { command: None })
    }
}

impl DoIt for FamilyCommand {
    fn doit<FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(&self, family: FamilyCreator, language: Option<String>, output: &mut impl Write) -> Result<bool, Box<dyn Error>> {
        match self {
            Self::Generate(command) => command.doit(family, language, output),
            Self::Validate(command) => command.doit(family, language, output),
            Self::Phonemes(command) => command.doit(family, language, output),
            Self::Spelling(command) => command.doit(family, language, output),
            Self::Lexicon(command) => command.doit(family, language, output),
            Self::Transform(command) => command.doit(family, language, output),
            Self::Information(command) => command.doit(family, language, output),
            Self::Analyze(command) => command.doit(family, language, output),
            Self::Help(command) => command.doit(family, language, output)
        }
    }
}

#[derive(Options)]
#[options(no_help_flag)]
pub struct FamilyArguments {
    /// prints out the text '<!-- Content auto-generated by Elbie -->' before any output. To change the name of the generator, use `--creator`.
    comment: bool,
    /// prints out the text '<!-- Content auto-generated by {{0}} -->' before any output, where '{{0}}' is replaced by the specified text. Also see `--comment`.
    creator: Option<String>,

    /// The source language for commands. If the tool has more than one language, and does not have a default language (see 'information' command), this option will be required for some commands.
    // NOTE: this is not under the commands, so that I can reuse the commands for the LanguageArguments object, where the language doesn't need to be specified.
    // FUTURE: If there were some way of "requiring" this based on the command chosen, that would be great. Or adding the required commands to the option based on generic type parameters or something. At best I could do macros now, but that gets icky quickly for lots of commands with different gumdrop options.
    language: Option<String>,

    #[options(command)]
    command: Option<FamilyCommand>
}

#[derive(Options)]
/// Print out this information. Use 'help COMMAND' to get help on a specific command.
pub struct LanguageShowUsage {
    #[options(free)]
    /// A command to display specific help for
    command: Option<String>
}

impl DoIt for LanguageShowUsage {
    fn doit<FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(&self, _: FamilyCreator, _: Option<String>, output: &mut impl Write) -> Result<bool, Box<dyn Error>> {
        let exe_name = env::current_exe().ok().as_deref().and_then(Path::file_name).map(OsStr::display).as_ref().map(ToString::to_string);
        let program = exe_name.as_deref().unwrap_or("elbie");

        let selected_command = self.command.as_deref();
        if let Some(command) = selected_command {
            match command {
                "generate" => show_usage::<GenerateWords>(program, Some(command), output)?,
                "validate" => show_usage::<ValidateWords>(program, Some(command), output)?,
                "phonemes" => show_usage::<ShowPhonemes>(program, Some(command), output)?,
                "spelling" => show_usage::<ShowSpelling>(program, Some(command), output)?,
                "lexicon" => show_usage::<FormatLexicon>(program, Some(command), output)?,
                "help" => show_usage::<Self>(program, Some(command), output)?,
                command => {
                    eprintln!("Unknown command '{command}'");
                    eprintln!();
                    show_usage::<LanguageArguments>(program, None, output)?;
                    return Ok(false);
                }
            }
        } else {
            show_usage::<LanguageArguments>(program, None, output)?;
        }

        Ok(true)
    }
}

#[derive(Options)]
pub enum LanguageCommand {
    /// Generates words for a language.
    Generate(GenerateWords),
    /// Validate a list of words for a language, verifying that it would be possible to generate them.
    Validate(ValidateWords),
    /// Prints out tables of phonemes for a language.
    Phonemes(ShowPhonemes),
    /// Prints out a table of orthographies for a language.
    Spelling(ShowSpelling),
    /// Loads a lexicon of words in CSV format for a language, validates them and prints out a formatted listing.
    Lexicon(FormatLexicon),
    /// Print out this information. Use 'help COMMAND' to get help on a specific command.
    Help(LanguageShowUsage)
}

impl Default for LanguageCommand {
    fn default() -> Self {
        Self::Help(LanguageShowUsage { command: None })
    }
}

impl DoIt for LanguageCommand {
    fn doit<FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(&self, family: FamilyCreator, language: Option<String>, output: &mut impl Write) -> Result<bool, Box<dyn Error>> {
        match self {
            Self::Generate(command) => command.doit(family, language, output),
            Self::Validate(command) => command.doit(family, language, output),
            Self::Phonemes(command) => command.doit(family, language, output),
            Self::Spelling(command) => command.doit(family, language, output),
            Self::Lexicon(command) => command.doit(family, language, output),
            Self::Help(command) => command.doit(family, language, output)
        }
    }
}

#[derive(Options)]
#[options(no_help_flag)]
pub struct LanguageArguments {
    /// prints out the text '<!-- Content auto-generated by Elbie -->' before any output. To change the name of the generator, use `--creator`.
    comment: bool,
    /// prints out the text '<!-- Content auto-generated by {{0}} -->' before any output, where '{{0}}' is replaced by the specified text. Also see `--comment`.
    creator: Option<String>,

    #[options(command)]
    command: Option<LanguageCommand>
}

fn run_command<FamilyCreator: FnOnce() -> Result<Family, ElbieError>, Command: DoIt + Default>(comment: Option<String>, language: Option<String>, command: Option<Command>, family: FamilyCreator,
                                                                                               output: &mut impl Write)
                                                                                               -> Result<bool, Box<dyn Error>> {
    if let Some(comment) = comment {
        writeln!(output, "<!-- Content auto-generated by {comment} -->")?
    }

    let result = command.unwrap_or_default().doit(family, language, output);

    match result {
        Err(err) => Err(format!("While running command: {err}").into()),
        Ok(value) => Ok(value)
    }
}

/**
The first argument (program name) should not be included.

*/
pub fn run_family<S: AsRef<str>, FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(args: &[S], family: FamilyCreator) {
    match run_family_with_output(args, family, &mut stdout()) {
        Ok(true) => (),
        Ok(false) => {
            // no errors, but command had warnings so output error code.
            process::exit(1)
        },
        Err(err) => {
            eprintln!("{err}");
            process::exit(1)
        }
    }
}

pub fn run_family_with_output<S: AsRef<str>, FamilyCreator: FnOnce() -> Result<Family, ElbieError>>(args: &[S], family: FamilyCreator, output: &mut impl Write) -> Result<bool, Box<dyn Error>> {
    let arguments = FamilyArguments::parse_args_default(args)?;
    run_command(arguments.creator.or_else(|| arguments.comment.then(|| "Elbie".to_owned())), arguments.language, arguments.command, family, output)
}

/**
Use this to run a command line that only works with one language. The arguments are the same as the usual, except that there is no language option, and the transform command is not available.

*/
pub fn run_language<S: AsRef<str>, Creator: FnOnce() -> Result<Language, ElbieError> + 'static>(args: &[S], name: &'static str, language: Creator) {
    match run_language_with_output(args, name, language, &mut stdout()) {
        Ok(true) => (),
        Ok(false) => {
            // no errors, but command had warnings so output error code.
            process::exit(1)
        },
        Err(err) => {
            eprintln!("{err}");
            process::exit(1)
        }
    }
}

fn run_language_with_output<S: AsRef<str>, Creator: FnOnce() -> Result<Language, ElbieError> + 'static>(args: &[S], name: &'static str, language: Creator, output: &mut impl Write)
                                                                                                        -> Result<bool, Box<dyn Error>> {
    let arguments = LanguageArguments::parse_args_default(args)?;
    run_command(arguments.creator.or_else(|| arguments.comment.then(|| "Elbie".to_owned())),
                Some(name.to_owned()),
                arguments.command,
                move || {
                    let mut family = Family::default();
                    family.default_language(name, language)?;
                    Ok(family)
                },
                output)
}
