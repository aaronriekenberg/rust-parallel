use anyhow::Context;

use itertools::Itertools;

use tracing::warn;

use std::{borrow::Cow, sync::Arc};

use crate::command_line_args::{COMMANDS_FROM_ARGS_SEPARATOR, CommandLineArgs};

#[derive(Debug, Eq, PartialEq)]
pub struct ApplyRegexToArgumentsResult {
    pub arguments: Vec<String>,
    pub modified_arguments: bool,
}

/// Used when replacement strings are given without a regex.
const WHOLE_INPUT_REGEX: &str = "(?s)(.*)";

pub struct RegexProcessor {
    command_line_regex: Option<CommandLineRegex>,
}

impl RegexProcessor {
    pub fn new(command_line_args: &CommandLineArgs) -> anyhow::Result<Arc<Self>> {
        let auto_regex = AutoCommandLineArgsRegex::new(command_line_args);

        let command_line_regex = match (auto_regex, &command_line_args.regex) {
            (Some(auto_regex), _) => Some(CommandLineRegex::new(&auto_regex.0)?),
            (_, Some(cla_regex)) => Some(CommandLineRegex::new(cla_regex)?),
            _ => Some(CommandLineRegex::new(WHOLE_INPUT_REGEX)?)
                .filter(|r| r.is_used_in(&command_line_args.command_and_initial_arguments)),
        };

        Ok(Arc::new(Self { command_line_regex }))
    }

    pub fn regex_mode(&self) -> bool {
        self.command_line_regex.is_some()
    }

    pub fn apply_regex_to_arguments(
        &self,
        arguments: &Vec<String>,
        input_data: &str,
    ) -> Option<ApplyRegexToArgumentsResult> {
        let command_line_regex = self.command_line_regex.as_ref()?;

        let mut results: Vec<String> = Vec::with_capacity(arguments.len());
        let mut found_input_data_match = false;
        let mut modified_arguments = false;

        for argument in arguments {
            match command_line_regex.expand(argument.into(), input_data) {
                Ok(result) => {
                    results.push(result.argument.to_string());
                    found_input_data_match = true;
                    modified_arguments = modified_arguments || result.modified_argument;
                }
                Err(ExpandError::RegexDoesNotMatchInputData) => {
                    results.push(argument.clone());
                }
            };
        }

        if !found_input_data_match {
            warn!("regex did not match input data: {}", input_data);
            None
        } else {
            Some(ApplyRegexToArgumentsResult {
                arguments: results,
                modified_arguments,
            })
        }
    }
}

#[derive(Debug)]
struct ExpandResult<'a> {
    argument: Cow<'a, str>,
    modified_argument: bool,
}

#[derive(thiserror::Error, Debug)]
enum ExpandError {
    #[error("regex does not match input data")]
    RegexDoesNotMatchInputData,
}

/// A path transform applied to a numbered capture group, selected by the
/// suffix after the group number: `{1.}`, `{1/}`, `{1//}`, `{1/.}`.
/// For group 0 the number may be omitted: `{.}`, `{/}`, `{//}`, `{/.}`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PathTransform {
    /// `.`: remove the extension from the last path component.
    RemoveExtension,
    /// `/`: remove everything up to and including the last `/`.
    Basename,
    /// `//`: the directory part, as `dirname` computes it.
    Dirname,
    /// `/.`: basename with the extension removed.
    BasenameRemoveExtension,
}

const PATH_TRANSFORMS: [(&str, PathTransform); 4] = [
    (".", PathTransform::RemoveExtension),
    ("/", PathTransform::Basename),
    ("//", PathTransform::Dirname),
    ("/.", PathTransform::BasenameRemoveExtension),
];

impl PathTransform {
    fn apply(self, value: &str) -> &str {
        match self {
            Self::RemoveExtension => remove_extension(value),
            Self::Basename => basename(value),
            Self::Dirname => dirname(value),
            Self::BasenameRemoveExtension => remove_extension(basename(value)),
        }
    }
}

/// Removes the last `.` and what follows it, if that `.` is in the last
/// path component: `a/b.tar.gz` -> `a/b.tar`, `sub.dir/foo` is unchanged.
fn remove_extension(value: &str) -> &str {
    let last_component_start = value.rfind('/').map_or(0, |i| i + 1);
    match value[last_component_start..].rfind('.') {
        Some(i) => &value[..last_component_start + i],
        None => value,
    }
}

/// Removes everything up to and including the last `/`: `dir/` -> ``.
fn basename(value: &str) -> &str {
    value.rfind('/').map_or(value, |i| &value[i + 1..])
}

/// The directory part: trailing slashes are ignored, a value with no `/`
/// gives `.`, and the root stays `/`: `dir/sub/` -> `dir`, `foo` -> `.`.
fn dirname(value: &str) -> &str {
    if value.is_empty() {
        return ".";
    }
    let trimmed = value.trim_end_matches('/');
    if trimmed.is_empty() {
        return "/";
    }
    match trimmed.rfind('/') {
        None => ".",
        Some(i) => match trimmed[..i].trim_end_matches('/') {
            "" => "/",
            parent => parent,
        },
    }
}

struct CommandLineRegex {
    regex: regex::Regex,
    numbered_group_match_keys: Vec<String>,
    numbered_group_path_transform_keys: Vec<Vec<(String, PathTransform)>>,
    named_group_to_match_key: Vec<(String, String)>,
}

impl CommandLineRegex {
    fn new(command_line_args_regex: &str) -> anyhow::Result<Self> {
        let regex = regex::Regex::new(command_line_args_regex)
            .context("CommandLineRegex::new: error creating regex")?;

        let capture_names = regex.capture_names();

        let mut numbered_group_match_keys = Vec::with_capacity(capture_names.len());

        let mut numbered_group_path_transform_keys = Vec::with_capacity(capture_names.len());

        let mut named_group_to_match_key = Vec::with_capacity(capture_names.len());

        for (i, capture_name_option) in capture_names.enumerate() {
            let match_key = format!("{{{i}}}");
            numbered_group_match_keys.push(match_key);

            let mut path_transform_keys = Vec::with_capacity(PATH_TRANSFORMS.len() * 2);
            for (suffix, transform) in PATH_TRANSFORMS {
                path_transform_keys.push((format!("{{{i}{suffix}}}"), transform));
                // make {.} have the same behavior as {0.}, like {} and {0}
                if i == 0 {
                    path_transform_keys.push((format!("{{{suffix}}}"), transform));
                }
            }
            numbered_group_path_transform_keys.push(path_transform_keys);

            if let Some(capture_name) = capture_name_option {
                let match_key = format!("{{{capture_name}}}");
                named_group_to_match_key.push((capture_name.to_owned(), match_key));
            }
        }

        Ok(Self {
            regex,
            numbered_group_match_keys,
            numbered_group_path_transform_keys,
            named_group_to_match_key,
        })
    }

    fn is_used_in(&self, arguments: &[String]) -> bool {
        let path_transform_keys = self.numbered_group_path_transform_keys.iter().flatten();
        std::iter::once("{}")
            .chain(self.numbered_group_match_keys.iter().map(String::as_str))
            .chain(path_transform_keys.map(|(key, _)| key.as_str()))
            .any(|key| arguments.iter().any(|argument| argument.contains(key)))
    }

    fn expand<'a>(
        &self,
        argument: Cow<'a, str>,
        input_data: &str,
    ) -> Result<ExpandResult<'a>, ExpandError> {
        let captures = self
            .regex
            .captures(input_data)
            .ok_or(ExpandError::RegexDoesNotMatchInputData)?;

        let mut argument = argument;
        let mut modified_argument = false;

        let mut update_argument = |match_key, match_value| {
            if argument.contains(match_key) {
                argument = Cow::from(argument.replace(match_key, match_value));
                modified_argument = true;
            }
        };

        // numbered capture groups
        for (i, match_option) in captures.iter().enumerate() {
            if let (Some(match_value), Some(match_key)) =
                (match_option, self.numbered_group_match_keys.get(i))
            {
                // make {} have the same behavior as {0}
                if i == 0 {
                    update_argument("{}", match_value.as_str());
                }
                update_argument(match_key, match_value.as_str());
            }
        }

        // path transforms of numbered capture groups
        for (i, match_option) in captures.iter().enumerate() {
            if let (Some(match_value), Some(path_transform_keys)) =
                (match_option, self.numbered_group_path_transform_keys.get(i))
            {
                for (match_key, transform) in path_transform_keys {
                    update_argument(match_key, transform.apply(match_value.as_str()));
                }
            }
        }

        // named capture groups
        for (group_name, match_key) in self.named_group_to_match_key.iter() {
            if let Some(match_value) = captures.name(group_name) {
                update_argument(match_key, match_value.as_str());
            }
        }

        Ok(ExpandResult {
            argument,
            modified_argument,
        })
    }
}

#[derive(Debug)]
struct AutoCommandLineArgsRegex(String);

impl AutoCommandLineArgsRegex {
    fn new(command_line_args: &CommandLineArgs) -> Option<Self> {
        if command_line_args.regex.is_none() && command_line_args.commands_from_args_mode() {
            Self::new_auto_interpolate_commands_from_args(command_line_args)
        } else {
            None
        }
    }

    fn new_auto_interpolate_commands_from_args(
        command_line_args: &CommandLineArgs,
    ) -> Option<Self> {
        let mut first = true;
        let mut argument_group_count = 0;

        for (separator, _group) in &command_line_args
            .command_and_initial_arguments
            .iter()
            .chunk_by(|arg| *arg == COMMANDS_FROM_ARGS_SEPARATOR)
        {
            if first {
                if separator {
                    return None;
                }
                first = false;
            } else if !separator {
                argument_group_count += 1;
            }
        }

        let argument_group_count = argument_group_count;

        let mut generated_regex = String::with_capacity(argument_group_count * 5);

        for i in 0..argument_group_count {
            if i != 0 {
                generated_regex.push(' ');
            }
            generated_regex.push_str("(.*)");
        }

        Some(Self(generated_regex))
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_regex_disabled() {
        let command_line_args = CommandLineArgs {
            regex: None,
            ..Default::default()
        };

        let regex_processor = RegexProcessor::new(&command_line_args).unwrap();

        assert!(!regex_processor.regex_mode());

        let arguments = vec!["{0}".to_string()];
        assert_eq!(
            regex_processor.apply_regex_to_arguments(&arguments, "input line"),
            None,
        );
    }

    #[test]
    fn test_regex_numbered_groups() {
        let command_line_args = CommandLineArgs {
            regex: Some("(.*),(.*)".to_string()),
            ..Default::default()
        };

        let regex_processor = RegexProcessor::new(&command_line_args).unwrap();

        assert!(regex_processor.regex_mode());

        let arguments = vec!["{1} {2}".to_string()];
        assert_eq!(
            regex_processor.apply_regex_to_arguments(&arguments, "hello,world"),
            Some(ApplyRegexToArgumentsResult {
                arguments: vec!["hello world".to_string()],
                modified_arguments: true,
            })
        );
    }

    #[test]
    fn test_regex_named_groups() {
        let command_line_args = CommandLineArgs {
            regex: Some("(?P<arg1>.*),(?P<arg2>.*)".to_string()),
            ..Default::default()
        };

        let regex_processor = RegexProcessor::new(&command_line_args).unwrap();

        assert!(regex_processor.regex_mode());

        let arguments = vec!["{arg1} {arg2}".to_string()];
        assert_eq!(
            regex_processor.apply_regex_to_arguments(&arguments, "hello,world"),
            Some(ApplyRegexToArgumentsResult {
                arguments: vec!["hello world".to_string()],
                modified_arguments: true,
            })
        );
    }

    #[test]
    fn test_regex_numbered_groups_json() {
        let command_line_args = CommandLineArgs {
            regex: Some("(.*),(.*)".to_string()),
            ..Default::default()
        };

        let regex_processor = RegexProcessor::new(&command_line_args).unwrap();

        assert!(regex_processor.regex_mode());

        let arguments =
            vec![r#"{"id": 123, "$zero": "{0}", "one": "{1}", "two": "{2}"}"#.to_string()];
        assert_eq!(
            regex_processor.apply_regex_to_arguments(&arguments, "hello,world",),
            Some(ApplyRegexToArgumentsResult {
                arguments: vec![
                    r#"{"id": 123, "$zero": "hello,world", "one": "hello", "two": "world"}"#
                        .to_string(),
                ],
                modified_arguments: true,
            })
        );
    }

    #[test]
    fn test_regex_numbered_groups_json_empty_group() {
        let command_line_args = CommandLineArgs {
            regex: Some("(.*),(.*)".to_string()),
            ..Default::default()
        };

        let regex_processor = RegexProcessor::new(&command_line_args).unwrap();

        assert!(regex_processor.regex_mode());

        let arguments =
            vec![r#"{"id": 123, "$zero": "{}", "one": "{1}", "two": "{2}"}"#.to_string()];
        assert_eq!(
            regex_processor.apply_regex_to_arguments(&arguments, "hello,world",),
            Some(ApplyRegexToArgumentsResult {
                arguments: vec![
                    r#"{"id": 123, "$zero": "hello,world", "one": "hello", "two": "world"}"#
                        .to_string(),
                ],
                modified_arguments: true,
            })
        );
    }

    #[test]
    fn test_regex_named_groups_json() {
        let command_line_args = CommandLineArgs {
            regex: Some("(?P<arg1>.*),(?P<arg2>.*)".to_string()),
            ..Default::default()
        };

        let regex_processor = RegexProcessor::new(&command_line_args).unwrap();

        assert!(regex_processor.regex_mode());

        let arguments =
            vec![r#"{"id": 123, "$zero": "{0}", "one": "{arg1}", "two": "{arg2}"}"#.to_string()];
        assert_eq!(
            regex_processor.apply_regex_to_arguments(&arguments, "hello,world",),
            Some(ApplyRegexToArgumentsResult {
                arguments: vec![
                    r#"{"id": 123, "$zero": "hello,world", "one": "hello", "two": "world"}"#
                        .to_string()
                ],
                modified_arguments: true,
            })
        );
    }

    #[test]
    fn test_regex_named_groups_json_empty_group() {
        let command_line_args = CommandLineArgs {
            regex: Some("(?P<arg1>.*),(?P<arg2>.*)".to_string()),
            ..Default::default()
        };

        let regex_processor = RegexProcessor::new(&command_line_args).unwrap();

        assert!(regex_processor.regex_mode());

        let arguments =
            vec![r#"{"id": 123, "$zero": "{}", "one": "{arg1}", "two": "{arg2}"}"#.to_string()];
        assert_eq!(
            regex_processor.apply_regex_to_arguments(&arguments, "hello,world",),
            Some(ApplyRegexToArgumentsResult {
                arguments: vec![
                    r#"{"id": 123, "$zero": "hello,world", "one": "hello", "two": "world"}"#
                        .to_string()
                ],
                modified_arguments: true,
            })
        );
    }

    #[test]
    fn test_regex_string_containing_dollar_curly_brace_variable() {
        let command_line_args = CommandLineArgs {
            regex: Some("(?P<arg1>.*),(?P<arg2>.*)".to_string()),
            ..Default::default()
        };

        let regex_processor = RegexProcessor::new(&command_line_args).unwrap();

        assert!(regex_processor.regex_mode());

        let arguments = vec![r#"{arg2}${FOO}{arg1}$BAR${BAR}{arg2}"#.to_string()];
        assert_eq!(
            regex_processor.apply_regex_to_arguments(&arguments, "hello,world"),
            Some(ApplyRegexToArgumentsResult {
                arguments: vec![r#"world${FOO}hello$BAR${BAR}world"#.to_string()],
                modified_arguments: true,
            })
        );
    }

    #[test]
    fn test_regex_not_matching_input_data() {
        let command_line_args = CommandLineArgs {
            regex: Some("(?P<arg1>.*),(?P<arg2>.*)".to_string()),
            ..Default::default()
        };

        let regex_processor = RegexProcessor::new(&command_line_args).unwrap();

        assert!(regex_processor.regex_mode());

        let arguments = vec!["{arg2},{arg1}".to_string()];
        assert_eq!(
            regex_processor.apply_regex_to_arguments(&arguments, "hello,world"),
            Some(ApplyRegexToArgumentsResult {
                arguments: vec!["world,hello".to_string()],
                modified_arguments: true,
            }),
        );

        assert_eq!(
            regex_processor.apply_regex_to_arguments(&arguments, "hello world"),
            None,
        );
    }

    #[test]
    fn test_regex_invalid() {
        let command_line_args = CommandLineArgs {
            regex: Some("(?Parg1>.*),(?P<arg2>.*)".to_string()),
            ..Default::default()
        };

        let result = RegexProcessor::new(&command_line_args);

        assert!(result.is_err());
    }

    #[test]
    fn test_path_transforms() {
        // (input, {.}, {/}, {//}, {/.}) as GNU Parallel 20261122 prints them
        let cases = [
            ("foo.jpg", "foo", "foo.jpg", ".", "foo"),
            ("sub/foo.jpg", "sub/foo", "foo.jpg", "sub", "foo"),
            ("sub.dir/foo", "sub.dir/foo", "foo", "sub.dir", "foo"),
            ("a.tar.gz", "a.tar", "a.tar.gz", ".", "a.tar"),
            (".bashrc", "", ".bashrc", ".", ""),
            ("dir/.bashrc", "dir/", ".bashrc", "dir", ""),
            ("a.", "a", "a.", ".", "a"),
            ("dir/", "dir/", "", ".", ""),
            ("dir/sub/", "dir/sub/", "", "dir", ""),
            ("/", "/", "", "/", ""),
            ("//x", "//x", "x", "/", "x"),
            ("a//b.c", "a//b", "b.c", "a", "b"),
            ("/abs/x.y", "/abs/x", "x.y", "/abs", "x"),
            ("noext", "noext", "noext", ".", "noext"),
            ("a/b/c", "a/b/c", "c", "a/b", "c"),
            ("./x.c", "./x", "x.c", ".", "x"),
            ("..", ".", "..", ".", "."),
            ("a..b", "a.", "a..b", ".", "a."),
            ("sp ace/f g.txt", "sp ace/f g", "f g.txt", "sp ace", "f g"),
            ("", "", "", ".", ""),
        ];

        for (input, remove_extension, basename, dirname, basename_remove_extension) in cases {
            assert_eq!(
                PathTransform::RemoveExtension.apply(input),
                remove_extension,
                "{{.}} of {input:?}"
            );
            assert_eq!(
                PathTransform::Basename.apply(input),
                basename,
                "{{/}} of {input:?}"
            );
            assert_eq!(
                PathTransform::Dirname.apply(input),
                dirname,
                "{{//}} of {input:?}"
            );
            assert_eq!(
                PathTransform::BasenameRemoveExtension.apply(input),
                basename_remove_extension,
                "{{/.}} of {input:?}"
            );
        }
    }

    #[test]
    fn test_regex_path_transforms() {
        let command_line_args = CommandLineArgs {
            regex: Some("(.*) (.*)".to_string()),
            ..Default::default()
        };

        let regex_processor = RegexProcessor::new(&command_line_args).unwrap();

        let arguments = vec![
            "{1.}".to_string(),
            "{2/}".to_string(),
            "{1//}".to_string(),
            "{2/.}".to_string(),
            "x{.}y".to_string(),
            "{/}".to_string(),
            "{0//}".to_string(),
            "{1}".to_string(),
        ];
        assert_eq!(
            regex_processor.apply_regex_to_arguments(&arguments, "a/b.c d/e.f"),
            Some(ApplyRegexToArgumentsResult {
                arguments: vec![
                    "a/b".to_string(),
                    "e.f".to_string(),
                    "a".to_string(),
                    "e".to_string(),
                    "xa/b.c d/ey".to_string(),
                    "e.f".to_string(),
                    "a/b.c d".to_string(),
                    "a/b.c".to_string(),
                ],
                modified_arguments: true,
            })
        );
    }

    #[test]
    fn test_auto_regex_command_line_regex() {
        let command_line_args = CommandLineArgs {
            regex: Some("(?Parg1>.*),(?P<arg2>.*)".to_string()),
            ..Default::default()
        };

        let auto_regex = AutoCommandLineArgsRegex::new(&command_line_args);

        assert!(auto_regex.is_none());
    }

    #[test]
    fn test_auto_regex_not_command_line_args_mode() {
        let command_line_args = CommandLineArgs {
            regex: None,
            command_and_initial_arguments: ["echo"].into_iter().map_into().collect(),
            ..Default::default()
        };

        let auto_regex = AutoCommandLineArgsRegex::new(&command_line_args);

        assert!(auto_regex.is_none());
    }

    #[test]
    fn test_auto_regex() {
        let command_line_args = CommandLineArgs {
            regex: None,
            command_and_initial_arguments: ["echo", ":::", "A", "B", ":::", "C", "D"]
                .into_iter()
                .map_into()
                .collect(),
            ..Default::default()
        };

        let auto_regex = AutoCommandLineArgsRegex::new(&command_line_args);

        assert!(auto_regex.is_some());
        assert_eq!(auto_regex.unwrap().0, "(.*) (.*)");
    }
}
