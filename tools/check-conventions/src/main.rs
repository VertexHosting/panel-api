//! Check the API's source layout without adding a dependency to the API binary.
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};
use syn::{ImplItem, Item, ItemImpl, Type, Visibility};

const GENERIC_ACTIONS: &[&str] = &[
    "get", "list", "create", "update", "edit", "save", "insert", "remove", "delete", "lookup",
    "find", "lock", "revoke", "set", "read", "write", "search", "rename",
];
const GENERIC_TYPES: &[&str] = &[
    "Input", "Output", "Create", "Update", "Details", "Summary", "Error", "Request", "Response",
];

#[derive(Default)]
struct Conventions {
    handlers: BTreeMap<String, PathBuf>,
    services: BTreeMap<String, String>,
    errors: Vec<String>,
}

impl Conventions {
    fn check(&mut self, root: &Path) -> Result<(), Box<dyn Error>> {
        let registry = fs::read_to_string(root.join("services.rs"))?;
        for item in syn::parse_file(&registry)?.items {
            let Item::Struct(services) = item else {
                continue;
            };
            if services.ident != "Services" {
                continue;
            }
            for field in services.fields {
                let Some(name) = field.ident else { continue };
                let Type::Path(ty) = &field.ty else { continue };
                let owner = ty.path.require_ident()?.to_string();
                self.services.insert(owner, name.to_string());
            }
        }
        if self.services.is_empty() {
            return Err("Missing service registry in services.rs".into());
        }

        self.check_directory(root, Path::new(""))
    }

    fn check_directory(&mut self, root: &Path, directory: &Path) -> Result<(), Box<dyn Error>> {
        for entry in fs::read_dir(root.join(directory))? {
            let entry = entry?;
            let path = directory.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                if !root.join(&path).with_extension("rs").is_file() {
                    self.report(&path, "put the module in a sibling <feature>.rs file");
                }
                self.check_directory(root, &path)?;
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let source = fs::read_to_string(entry.path())?;
                let file = syn::parse_file(&source)?;
                self.check_file(root, &path, &file);
            }
        }
        Ok(())
    }

    fn check_file(&mut self, root: &Path, path: &Path, file: &syn::File) {
        let mut parts = path.iter();
        let Some(layer) = parts.next() else { return };
        let feature = parts.next().and_then(|part| Path::new(part).file_stem());
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        if matches!(name.as_ref(), "mod" | "mutations" | "inventory")
            || GENERIC_ACTIONS.contains(&name.as_ref())
        {
            self.report(path, "group related operations under a feature name");
        }
        if parts.next().is_none() && (layer == "routes" || layer == "handlers") {
            let other = if layer == "routes" {
                "handlers"
            } else {
                "routes"
            };
            if !root.join(other).join(format!("{name}.rs")).is_file() {
                self.report(path, &format!("missing matching {other}/{name}.rs"));
            }
        }

        let mut implemented = BTreeSet::new();
        let mut last_section = 0;
        for item in &file.items {
            let section = match item {
                Item::Mod(module) if module.content.is_some() => continue,
                Item::Mod(_) | Item::Use(_) => 1,
                Item::Const(_) | Item::Static(_) => 2,
                Item::Struct(s) => self.check_type(path, &s.ident.to_string()),
                Item::Enum(e) => self.check_type(path, &e.ident.to_string()),
                Item::Type(_) => 3,
                Item::Impl(block) => {
                    if block.trait_.is_none()
                        && let Type::Path(ty) = &*block.self_ty
                    {
                        let Some(segment) = ty.path.segments.last() else {
                            continue;
                        };
                        let owner = segment.ident.to_string();
                        if owner.ends_with("Service") && !implemented.insert(owner.clone()) {
                            self.report(path, &format!("combine the {owner} impls in this file"));
                        }
                        if let Some(module) = self.services.get(&owner)
                            && (layer != "services" || feature != Some(module.as_ref()))
                        {
                            self.report(path, &format!("{owner} belongs under services/{module}"));
                        }
                        self.check_methods(path, block, &owner);
                    }
                    5
                }
                Item::Fn(f) => {
                    if !matches!(f.vis, Visibility::Inherited) && f.sig.asyncness.is_some() {
                        let action = f.sig.ident.to_string();
                        if layer == "handlers" {
                            if let Some(previous) =
                                self.handlers.insert(action.clone(), path.to_owned())
                            {
                                self.report(
                                    path,
                                    &format!("{action} already exists in {}", previous.display()),
                                );
                            }
                            self.check_action(path, &action);
                        } else if layer == "db" {
                            self.check_action(path, &action);
                        }
                    }
                    if matches!(f.vis, Visibility::Inherited) {
                        7
                    } else {
                        6
                    }
                }
                _ => continue,
            };
            if section < last_section {
                self.report(path, "order imports, constants, data types, service, impls, public functions, private helpers");
                break;
            }
            last_section = section;
        }
    }

    fn check_type(&mut self, path: &Path, name: &str) -> u8 {
        if GENERIC_TYPES.contains(&name) {
            self.report(path, &format!("give {name} a resource name"));
        }
        if let Some(module) = self.services.get(name)
            && path != Path::new("services").join(module).with_extension("rs")
        {
            self.report(path, &format!("define {name} in services/{module}.rs"));
        }
        if name.ends_with("Service") { 4 } else { 3 }
    }

    fn check_methods(&mut self, path: &Path, block: &ItemImpl, owner: &str) {
        let mut private = false;
        for (index, item) in block.items.iter().enumerate() {
            let ImplItem::Fn(method) = item else { continue };
            let name = method.sig.ident.to_string();
            if name == "new" {
                if index != 0 {
                    self.report(path, &format!("place {owner}::new first"));
                }
                continue;
            }
            if matches!(method.vis, Visibility::Inherited) {
                private = true;
            } else {
                if private {
                    self.report(path, &format!("move {owner}::{name} above private helpers"));
                }
                if owner.ends_with("Service") && method.sig.asyncness.is_some() {
                    self.check_action(path, &name);
                }
            }
        }
    }

    fn check_action(&mut self, path: &Path, action: &str) {
        if GENERIC_ACTIONS.contains(&action) {
            self.report(
                path,
                &format!("include the resource in {action}, e.g. list_users"),
            );
        }
    }

    fn report(&mut self, path: &Path, message: &str) {
        self.errors.push(format!("{} — {message}", path.display()));
    }
}

fn main() -> Result<ExitCode, Box<dyn Error>> {
    // Cargo can reuse a cached binary built in a different checkout.
    let start = match std::env::var_os("CARGO_MANIFEST_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => std::env::current_dir()?,
    };
    let workspace = start
        .ancestors()
        .find(|dir| dir.join("tools/check-conventions/Cargo.toml").is_file())
        .ok_or("Run check-conventions from inside the vPanel API workspace")?;
    let source = workspace.join("crates/vpanel-api/src");
    let mut conventions = Conventions::default();
    conventions.check(&source)?;
    if conventions.errors.is_empty() {
        println!("API conventions passed");
        return Ok(ExitCode::SUCCESS);
    }
    conventions.errors.sort();
    for message in conventions.errors {
        eprintln!("{message}");
    }
    Ok(ExitCode::FAILURE)
}
