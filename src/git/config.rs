use crate::git;

#[derive(Debug, Default)]
pub struct Identity {
    pub name: Option<String>,
    pub email: Option<String>,
}

pub fn read() -> Identity {
    Identity {
        name: get("user.name"),
        email: get("user.email"),
    }
}

// Missing key (exit 1), git not installed, or any other failure all map to None.
fn get(key: &str) -> Option<String> {
    git::run(&["config", "--get", key])
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
