#[derive(Clone, Copy)]
pub(crate) struct Parameter<'a> {
    pub(crate) name: &'a str,
    pub(crate) keyword_only: bool,
    pub(crate) has_default: bool,
    pub(crate) variadic: bool,
    pub(crate) callback: bool,
}

pub(crate) struct Bound<T> {
    pub(crate) values: Vec<Option<T>>,
    pub(crate) rest: Vec<T>,
}

pub(crate) fn bind<'a, T>(
    parameters: &[Parameter<'_>],
    arguments: impl IntoIterator<Item = (Option<&'a str>, T)>,
) -> Result<Bound<T>, String> {
    let arguments: Vec<_> = arguments.into_iter().collect();
    let has_callback = arguments.iter().any(|(name, _)| *name == Some("$callback"));
    let callback = if has_callback {
        Some(
            parameters
                .iter()
                .position(|parameter| parameter.callback)
                .ok_or_else(|| "function has no designated callback parameter".to_owned())?,
        )
    } else {
        None
    };
    let mut values: Vec<Option<T>> = (0..parameters.len()).map(|_| None).collect();
    let mut rest = Vec::new();
    let mut next = 0;
    let mut saw_keyword = false;
    for (name, value) in arguments {
        if let Some(name) = name {
            saw_keyword = true;
            let index = if name == "$callback" {
                callback.expect("callback checked")
            } else {
                parameters
                    .iter()
                    .position(|parameter| parameter.name == name)
                    .ok_or_else(|| format!("unexpected keyword argument '{name}'"))?
            };
            if parameters[index].variadic && !rest.is_empty() {
                return Err(format!(
                    "multiple values for argument '{}'",
                    parameters[index].name
                ));
            }
            if values[index].replace(value).is_some() {
                return Err(format!(
                    "multiple values for argument '{}'",
                    parameters[index].name
                ));
            }
        } else {
            if saw_keyword {
                return Err("positional argument follows keyword argument".into());
            }
            if callback == Some(next) {
                next += 1;
            }
            if next < parameters.len() && parameters[next].variadic {
                rest.push(value);
            } else if next < parameters.len() && !parameters[next].keyword_only {
                values[next] = Some(value);
                next += 1;
            } else {
                return Err("too many positional arguments".into());
            }
        }
    }
    for (parameter, value) in parameters.iter().zip(&values) {
        if value.is_none() && !parameter.variadic && !parameter.has_default {
            return Err(format!("missing argument '{}'", parameter.name));
        }
    }
    Ok(Bound { values, rest })
}
