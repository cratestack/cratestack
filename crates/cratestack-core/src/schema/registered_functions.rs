//! `datasource { functions = [...] }` (cratestack#1209).

use super::Datasource;
use super::default_functions::function_call;

/// The functions `datasource { functions = [...] }` registers, in order.
/// `Ok(empty)` when there is no datasource or no `functions` entry; `Err`
/// with a message when the entry is not a list of quoted function names.
pub fn registered_functions(datasource: Option<&Datasource>) -> Result<Vec<&str>, String> {
    let Some(entry) =
        datasource.and_then(|datasource| datasource.entries.iter().find(|e| e.key == "functions"))
    else {
        return Ok(Vec::new());
    };
    let expected = "`functions` must be a list of quoted function names, like \
                    `functions = [\"my_fn\", \"public.other_fn\"]`";
    let list = entry
        .value
        .trim()
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .ok_or_else(|| expected.to_owned())?;
    let mut names = Vec::new();
    for item in list
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
    {
        let name = item
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .filter(|name| is_function_name(name))
            .ok_or_else(|| format!("{expected}; `{item}` is not one"))?;
        names.push(name);
    }
    Ok(names)
}

fn is_function_name(name: &str) -> bool {
    !name.ends_with('.')
        && !name.contains("..")
        && function_call(&format!("{name}()")).is_some_and(|c| c.name == name && c.is_bare())
}
