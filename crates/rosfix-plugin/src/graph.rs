//! Queries over the launch graph.
//!
//! Each [`LaunchFile`] is one system as it would run: the nodes it starts, including
//! through includes. Ask cross-node questions (who publishes this topic?) of one launch
//! file. A file included by two analysed launch files appears under both, so
//! [`Graph::nodes`] can yield the same declaration more than once.

use crate::{Endpoint, EndpointKind, Graph, LaunchFile, Node};
use std::collections::BTreeMap;

/// A node paired with one of its endpoints.
pub type NodeEndpoint<'a> = (&'a Node, &'a Endpoint);

/// A topic in one launch file: its publishers and subscriptions.
#[derive(Debug, Clone)]
pub struct Topic<'a> {
    /// Resolved topic name, such as `/robot/scan`.
    pub name: &'a str,
    /// Nodes publishing to it.
    pub publishers: Vec<NodeEndpoint<'a>>,
    /// Nodes subscribed to it.
    pub subscriptions: Vec<NodeEndpoint<'a>>,
}

impl Graph {
    /// Every node of every launch file (see the module docs about repeats).
    pub fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.launch_files.iter().flat_map(|l| &l.nodes)
    }
}

impl LaunchFile {
    /// True when rosfix interpreted the whole launch file and found the source of every
    /// node's endpoints. When false, "nobody publishes X" may be a gap in the analysis.
    pub fn is_complete(&self) -> bool {
        !self.partial && self.nodes.iter().all(|n| n.endpoints_complete)
    }

    /// The node with fully qualified name `fq_name`, such as `/robot/driver`.
    pub fn node(&self, fq_name: &str) -> Option<&Node> {
        self.nodes
            .iter()
            .find(|n| n.fq_name.as_deref() == Some(fq_name))
    }

    /// Every endpoint of every node.
    pub fn endpoints(&self) -> impl Iterator<Item = NodeEndpoint<'_>> {
        self.nodes
            .iter()
            .flat_map(|n| n.endpoints.iter().map(move |e| (n, e)))
    }

    /// The topics of this launch file, sorted by name.
    pub fn topics(&self) -> Vec<Topic<'_>> {
        let mut by_name: BTreeMap<&str, Topic<'_>> = BTreeMap::new();
        for (node, e) in self.endpoints().filter(|(_, e)| e.kind.is_topic()) {
            let t = by_name.entry(e.name.as_str()).or_insert_with(|| Topic {
                name: &e.name,
                publishers: Vec::new(),
                subscriptions: Vec::new(),
            });
            if e.kind == EndpointKind::Publisher {
                t.publishers.push((node, e));
            } else {
                t.subscriptions.push((node, e));
            }
        }
        by_name.into_values().collect()
    }

    /// One topic by resolved name.
    pub fn topic(&self, name: &str) -> Option<Topic<'_>> {
        self.topics().into_iter().find(|t| t.name == name)
    }

    /// The services of this launch file, sorted by name.
    pub fn services(&self) -> Vec<Exchange<'_>> {
        self.exchanges(EndpointKind::ServiceServer, EndpointKind::ServiceClient)
    }

    /// The actions of this launch file, sorted by name.
    pub fn actions(&self) -> Vec<Exchange<'_>> {
        self.exchanges(EndpointKind::ActionServer, EndpointKind::ActionClient)
    }

    fn exchanges(&self, server: EndpointKind, client: EndpointKind) -> Vec<Exchange<'_>> {
        let mut by_name: BTreeMap<&str, Exchange<'_>> = BTreeMap::new();
        for (node, e) in self.endpoints() {
            let is_server = e.kind == server;
            if !is_server && e.kind != client {
                continue;
            }
            let x = by_name.entry(e.name.as_str()).or_insert_with(|| Exchange {
                name: &e.name,
                servers: Vec::new(),
                clients: Vec::new(),
            });
            if is_server {
                x.servers.push((node, e));
            } else {
                x.clients.push((node, e));
            }
        }
        by_name.into_values().collect()
    }
}

/// A service or action in one launch file: the nodes serving it and calling it.
#[derive(Debug, Clone)]
pub struct Exchange<'a> {
    /// Resolved name, such as `/robot/reset`.
    pub name: &'a str,
    /// Nodes serving it.
    pub servers: Vec<NodeEndpoint<'a>>,
    /// Nodes calling it.
    pub clients: Vec<NodeEndpoint<'a>>,
}

#[cfg(test)]
mod tests {
    use crate::testing::{EndpointSpec, InputBuilder, NodeSpec};
    use crate::{EndpointKind, Reliability};

    #[test]
    fn topics_group_publishers_and_subscriptions() {
        let input = InputBuilder::new()
            .node(
                NodeSpec::new("cam", "driver")
                    .name("cam")
                    .endpoint(
                        EndpointSpec::publisher("/image").reliability(Reliability::BestEffort),
                    )
                    .endpoint(EndpointSpec::new(EndpointKind::ServiceServer, "/reset")),
            )
            .node(
                NodeSpec::new("viz", "viewer")
                    .name("viewer")
                    .endpoint(EndpointSpec::subscription("/image")),
            )
            .build();
        let lf = &input.graph.launch_files[0];
        assert!(lf.is_complete());
        let topics = lf.topics();
        assert_eq!(topics.len(), 1, "services are not topics");
        let t = lf.topic("/image").unwrap();
        assert_eq!(t.publishers.len(), 1);
        assert_eq!(t.subscriptions[0].0.name.as_deref(), Some("viewer"));
        assert_eq!(
            lf.node("/cam").unwrap().executable.as_deref(),
            Some("driver")
        );
        assert_eq!(input.graph.nodes().count(), 2);
        assert_eq!(lf.endpoints().count(), 3);
    }

    #[test]
    fn services_and_actions_pair_servers_with_clients() {
        let input = InputBuilder::new()
            .node(
                NodeSpec::new("nav", "planner")
                    .endpoint(EndpointSpec::new(EndpointKind::ServiceServer, "/plan"))
                    .endpoint(EndpointSpec::new(EndpointKind::ActionServer, "/navigate")),
            )
            .node(
                NodeSpec::new("bt", "runner")
                    .endpoint(EndpointSpec::new(EndpointKind::ServiceClient, "/plan"))
                    .endpoint(EndpointSpec::new(EndpointKind::ServiceClient, "/clear"))
                    .endpoint(EndpointSpec::new(EndpointKind::ActionClient, "/navigate"))
                    .endpoint(EndpointSpec::publisher("/plan")),
            )
            .build();
        let lf = &input.graph.launch_files[0];
        let services = lf.services();
        let names: Vec<_> = services.iter().map(|s| s.name).collect();
        assert_eq!(names, ["/clear", "/plan"]);
        assert!(services[0].servers.is_empty() && services[0].clients.len() == 1);
        assert_eq!(
            (services[1].servers.len(), services[1].clients.len()),
            (1, 1)
        );
        let actions = lf.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(
            actions[0].servers[0].0.executable.as_deref(),
            Some("planner")
        );
    }
}
