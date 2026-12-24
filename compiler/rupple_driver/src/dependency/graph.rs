use std::collections::{HashMap, VecDeque};

use rupple_frontend::CrateIdentity;

use crate::{Error, Result, library::LibraryDependency};

#[derive(Debug)]
pub(crate) struct ResolvedDependencyGraph {
    // owns the resolved dependencies
    nodes: Vec<LibraryDependency>,
    root_dependencies: Box<[usize]>,
    // contains the node indices in the order they should be linked
    link_order: Box<[usize]>,
}

impl ResolvedDependencyGraph {
    /// Creates a new graph of dependencies from the given dependencies
    pub(crate) fn new(
        dependencies: Vec<LibraryDependency>,
        direct_dependencies: &[CrateIdentity],
    ) -> Result<Self> {
        let count = dependencies.len();
        let mut lookup: HashMap<CrateIdentity, usize> = HashMap::new();

        // This stores the index of each dependency as they were given in the lookup table
        // WARNING: This currently uses clone, which is not ideal as dependencies can grow
        // exponentially, which we will fix when this works
        //
        // For example;
        // 0: A
        // 1: B
        // 2: C
        for (index, dep) in dependencies.iter().enumerate() {
            if lookup.insert(dep.identity().clone(), index).is_some() {
                return Err(Error::Toolchain("Duplicate dependency found!".to_string()));
            }
        }

        // edges[i] contains indices of dependencies required by node i
        // For example, if we have dependencies A, B and C
        // so our indices are 0 = A, 1 = B, 2 = C
        // and if both A and B depend on C, our
        // edges would be:
        // 0: [2], // A
        // 1: [2], // B
        // 2: [] // C
        //
        // Here, 0 and 1 have index 2 in their vector because they both depend
        // on C, whose index is 2 in nodes
        let mut edges: Vec<Vec<usize>> = vec![Vec::new(); count];
        let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); count];

        for (index, dependency) in dependencies.iter().enumerate() {
            for req_dep in dependency.required_crates.iter() {
                let dep = lookup.get(req_dep).ok_or_else(|| {
                    Error::Toolchain("error occured while resolving dependncy".to_string())
                })?;

                edges[index].push(*dep);
                dependents[*dep].push(index);
            }
        }

        let link_order = Self::calculate_dependency_order(&edges, &dependents)
            .ok_or_else(|| Error::Toolchain("dependency cycle detected!".to_string()))?
            .into_boxed_slice();

        let root_dependencies: Box<[usize]> = direct_dependencies
            .iter()
            .map(|identity| {
                lookup.get(identity).copied().ok_or_else(|| {
                    Error::Toolchain("error while calculating root dependencies".to_string())
                })
            })
            .collect::<Result<Box<[_]>>>()?;

        Ok(Self {
            nodes: dependencies,
            root_dependencies,
            link_order,
        })
    }

    /// Calculates the order that the dependencies should be linked
    fn calculate_dependency_order(
        edges: &[Vec<usize>],
        dependents: &[Vec<usize>],
    ) -> Option<Vec<usize>> {
        // The vec containing the number of dependents any dependency has.
        let mut pending: Vec<usize> = dependents.iter().map(Vec::len).collect();

        // These are ready to be processed already because no dependency depends
        // on them
        let mut ready: VecDeque<usize> = pending
            .iter()
            .enumerate()
            .filter_map(|(index, &dep_count)| (dep_count == 0).then_some(index))
            .collect();

        let mut order: Vec<usize> = Vec::with_capacity(edges.len());

        // Keep looping until we have items in ready state;
        // ready to be processed, cuz we gotta finish them
        while let Some(current) = ready.pop_front() {
            // If this is ready to be processed,
            // that means it has no more dependency left;
            // or didn't even have them in the first place.
            order.push(current);

            // The `current` dependency was finalized and pushed
            // to order, so whatever dependencies it had,
            // their dependent count decreases by 1
            for &dependency in &edges[current] {
                // The number of pending dependencies
                // of the dependency goes down by 1
                pending[dependency] -= 1;

                // It has no more dependents left, so we can
                // mark it ready
                if pending[dependency] == 0 {
                    ready.push_back(dependency);
                }
            }
        }

        // If we have the same number of dependencies to be linked (`order`)
        // as the dependencies with n number of dependencies we had gotten;
        // we couldn't process all, that means there was a cycle,
        // which is indicated by None returned from here
        (order.len() == edges.len()).then_some(order)
    }

    pub(crate) fn dependencies(&self) -> impl Iterator<Item = &LibraryDependency> {
        self.nodes.iter()
    }

    pub(crate) fn direct_dependencies(&self) -> impl Iterator<Item = &LibraryDependency> {
        self.root_dependencies
            .iter()
            .map(|&index| &self.nodes[index])
    }

    pub(crate) fn dependencies_in_link_order(&self) -> impl Iterator<Item = &LibraryDependency> {
        self.link_order.iter().map(|&index| &self.nodes[index])
    }
}
