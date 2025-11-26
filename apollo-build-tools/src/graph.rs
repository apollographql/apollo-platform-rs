use cargo_metadata::{Metadata, MetadataCommand, Package, PackageId};
use miette::{bail, IntoDiagnostic, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrateInfo {
    pub name: String,
    pub version: String,
    pub path: std::path::PathBuf,
    pub dependencies: Vec<String>,
    pub dependents: Vec<String>,
}

pub struct DependencyGraph {
    metadata: Metadata,
    workspace_members: HashSet<String>,
    /// Map from crate name to its workspace dependencies
    dependencies: HashMap<String, Vec<String>>,
    /// Map from crate name to crates that depend on it
    dependents: HashMap<String, Vec<String>>,
}

impl DependencyGraph {
    pub fn new(workspace_root: &Path) -> Result<Self> {
        let metadata = MetadataCommand::new()
            .manifest_path(workspace_root.join("Cargo.toml"))
            .exec()
            .into_diagnostic()?;

        let workspace_members: HashSet<String> = metadata
            .workspace_members
            .iter()
            .filter_map(|id| metadata.packages.iter().find(|p| &p.id == id))
            .map(|p| p.name.clone())
            .collect();

        let mut dependencies: HashMap<String, Vec<String>> = HashMap::new();
        let mut dependents: HashMap<String, Vec<String>> = HashMap::new();

        // Initialize empty vectors for all workspace members
        for name in &workspace_members {
            dependencies.insert(name.clone(), Vec::new());
            dependents.insert(name.clone(), Vec::new());
        }

        // Build dependency graph (only for workspace members)
        for member_id in &metadata.workspace_members {
            let package = metadata
                .packages
                .iter()
                .find(|p| &p.id == member_id)
                .expect("Workspace member not found in packages");

            let mut pkg_deps = Vec::new();

            for dep in &package.dependencies {
                // Only track normal dependencies that are workspace members
                // Skip dev and build dependencies to avoid circular deps
                if dep.kind != cargo_metadata::DependencyKind::Normal {
                    continue;
                }
                if workspace_members.contains(&dep.name) {
                    pkg_deps.push(dep.name.clone());

                    // Add reverse dependency
                    dependents
                        .entry(dep.name.clone())
                        .or_default()
                        .push(package.name.clone());
                }
            }

            dependencies.insert(package.name.clone(), pkg_deps);
        }

        Ok(Self {
            metadata,
            workspace_members,
            dependencies,
            dependents,
        })
    }

    /// Get all crates in the workspace
    pub fn list_crates(&self) -> Vec<CrateInfo> {
        let mut crates: Vec<CrateInfo> = self
            .metadata
            .workspace_members
            .iter()
            .filter_map(|id| self.get_package_by_id(id))
            .map(|pkg| {
                let deps = self
                    .dependencies
                    .get(&pkg.name)
                    .cloned()
                    .unwrap_or_default();
                let dependents = self.dependents.get(&pkg.name).cloned().unwrap_or_default();

                CrateInfo {
                    name: pkg.name.clone(),
                    version: pkg.version.to_string(),
                    path: pkg.manifest_path.parent().unwrap().to_path_buf().into(),
                    dependencies: deps,
                    dependents,
                }
            })
            .collect();

        crates.sort_by(|a, b| a.name.cmp(&b.name));
        crates
    }

    /// Get a crate by name
    pub fn get_crate(&self, name: &str) -> Result<CrateInfo> {
        let pkg = self
            .get_package_by_name(name)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", name))?;

        let deps = self.dependencies.get(name).cloned().unwrap_or_default();
        let dependents = self.dependents.get(name).cloned().unwrap_or_default();

        Ok(CrateInfo {
            name: pkg.name.clone(),
            version: pkg.version.to_string(),
            path: pkg.manifest_path.parent().unwrap().to_path_buf().into(),
            dependencies: deps,
            dependents,
        })
    }

    /// Get workspace dependencies of a crate
    pub fn get_dependencies(&self, name: &str) -> Result<Vec<String>> {
        if !self.workspace_members.contains(name) {
            bail!("Crate '{}' not found in workspace", name);
        }

        Ok(self.dependencies.get(name).cloned().unwrap_or_default())
    }

    /// Get crates that depend on the given crate
    pub fn get_dependents(&self, name: &str) -> Result<Vec<String>> {
        if !self.workspace_members.contains(name) {
            bail!("Crate '{}' not found in workspace", name);
        }

        Ok(self.dependents.get(name).cloned().unwrap_or_default())
    }

    /// Get all transitive dependents (crates that depend on this crate, directly or indirectly)
    pub fn get_transitive_dependents(&self, name: &str) -> Result<Vec<String>> {
        if !self.workspace_members.contains(name) {
            bail!("Crate '{}' not found in workspace", name);
        }

        let mut result = Vec::new();
        let mut visited = HashSet::new();
        let mut queue = vec![name.to_string()];

        while let Some(current) = queue.pop() {
            if visited.contains(&current) {
                continue;
            }
            visited.insert(current.clone());

            if current != name {
                result.push(current.clone());
            }

            if let Some(deps) = self.dependents.get(&current) {
                for dep in deps {
                    if !visited.contains(dep) {
                        queue.push(dep.clone());
                    }
                }
            }
        }

        Ok(result)
    }

    /// Get all transitive dependencies (crates this crate depends on, directly or indirectly)
    pub fn get_transitive_dependencies(&self, name: &str) -> Result<Vec<String>> {
        if !self.workspace_members.contains(name) {
            bail!("Crate '{}' not found in workspace", name);
        }

        let mut result = Vec::new();
        let mut visited = HashSet::new();
        let mut queue = vec![name.to_string()];

        while let Some(current) = queue.pop() {
            if visited.contains(&current) {
                continue;
            }
            visited.insert(current.clone());

            if current != name {
                result.push(current.clone());
            }

            if let Some(deps) = self.dependencies.get(&current) {
                for dep in deps {
                    if !visited.contains(dep) {
                        queue.push(dep.clone());
                    }
                }
            }
        }

        Ok(result)
    }

    /// Sort crates in dependency order (dependencies before dependents)
    pub fn topological_sort(&self, crates: &[String]) -> Result<Vec<String>> {
        let crate_set: HashSet<_> = crates.iter().cloned().collect();

        // Build in-degree map for the subset
        let mut in_degree: HashMap<String, usize> = HashMap::new();
        let mut adj: HashMap<String, Vec<String>> = HashMap::new();

        for name in crates {
            in_degree.insert(name.clone(), 0);
            adj.insert(name.clone(), Vec::new());
        }

        for name in crates {
            if let Some(deps) = self.dependencies.get(name) {
                for dep in deps {
                    if crate_set.contains(dep) {
                        adj.get_mut(dep).unwrap().push(name.clone());
                        *in_degree.get_mut(name).unwrap() += 1;
                    }
                }
            }
        }

        // Kahn's algorithm
        let mut queue: Vec<String> = in_degree
            .iter()
            .filter(|(_, &deg)| deg == 0)
            .map(|(name, _)| name.clone())
            .collect();

        let mut result = Vec::new();

        while let Some(current) = queue.pop() {
            result.push(current.clone());

            for neighbor in adj.get(&current).unwrap_or(&Vec::new()) {
                let deg = in_degree.get_mut(neighbor).unwrap();
                *deg -= 1;
                if *deg == 0 {
                    queue.push(neighbor.clone());
                }
            }
        }

        if result.len() != crates.len() {
            bail!("Circular dependency detected in crates");
        }

        Ok(result)
    }

    /// Print the dependency graph
    pub fn print_graph(&self) {
        println!("Workspace Dependency Graph:");
        println!();

        let mut crates = self.list_crates();
        crates.sort_by(|a, b| a.name.cmp(&b.name));

        for krate in crates {
            println!("{} v{}", krate.name, krate.version);

            if !krate.dependencies.is_empty() {
                println!("  Dependencies:");
                for dep in &krate.dependencies {
                    println!("    - {dep}");
                }
            }

            if !krate.dependents.is_empty() {
                println!("  Used by:");
                for dep in &krate.dependents {
                    println!("    - {dep}");
                }
            }

            println!();
        }
    }

    fn get_package_by_id(&self, id: &PackageId) -> Option<&Package> {
        self.metadata.packages.iter().find(|p| &p.id == id)
    }

    fn get_package_by_name(&self, name: &str) -> Option<&Package> {
        self.metadata
            .packages
            .iter()
            .find(|p| p.name == name && self.workspace_members.contains(&p.name))
    }
}
