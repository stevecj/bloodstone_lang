#[derive(Clone, Copy)]
pub(crate) struct Parameter<'a> {
    pub(crate) name: &'a str,
    pub(crate) keyword_only: bool,
    pub(crate) has_default: bool,
    pub(crate) variadic: bool,
}

pub(crate) struct Bound<T> {
    pub(crate) values: Vec<Option<T>>,
    pub(crate) rest: Vec<T>,
}

pub(crate) fn bind<'a, T>(
    parameters: &[Parameter<'_>],
    arguments: impl IntoIterator<Item = (Option<&'a str>, T)>,
) -> Result<Bound<T>, String> {
    let mut values: Vec<Option<T>> = (0..parameters.len()).map(|_| None).collect();
    let mut rest = Vec::new();
    let mut next = 0;
    let mut saw_keyword = false;
    for (name, value) in arguments {
        if let Some(name) = name {
            saw_keyword = true;
            let index = parameters
                .iter()
                .position(|parameter| parameter.name == name && !parameter.variadic)
                .ok_or_else(|| format!("unexpected keyword argument '{name}'"))?;
            if values[index].replace(value).is_some() {
                return Err(format!("multiple values for argument '{name}'"));
            }
        } else {
            if saw_keyword {
                return Err("positional argument follows keyword argument".into());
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
