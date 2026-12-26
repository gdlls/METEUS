//! Brigadier-compatible command tree: building, per-player `commands` packet encoding,
//! parsing with vanilla's exact error positions and messages, and tab completion.
//!
//! Ported from `com.mojang.brigadier.CommandDispatcher` (parseNodes, getCompletionSuggestions),
//! `StringReader`, the argument types METEUS uses (bool, integer, double, string) and Paper's
//! failure message (`Commands.finishParsing`). Bukkit-style commands ("label + greedy args,
//! server-side suggestions") are built with [`CommandTree::legacy`], which mirrors how Paper
//! exposes plugin commands to the client.

use mc_proto::packets::play::{CommandNode, Commands};
use mc_text::{ClickEvent, Component, Named};

pub type NodeId = usize;
pub const ROOT: NodeId = 0;

/// Argument parsers (the subset of `command_argument_type` METEUS uses).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Parser {
    Bool,
    Int {
        min: i32,
        max: i32,
    },
    Double {
        min: f64,
        max: f64,
    },
    /// `StringArgumentType.word()`: unquoted characters only.
    Word,
    /// `StringArgumentType.string()`: one word or a quoted phrase.
    Phrase,
    /// `StringArgumentType.greedyString()`: the rest of the input.
    Greedy,
}

impl Parser {
    pub const INT: Parser = Parser::Int {
        min: i32::MIN,
        max: i32::MAX,
    };
    pub fn int_min(min: i32) -> Parser {
        Parser::Int { min, max: i32::MAX }
    }
    pub fn int_range(min: i32, max: i32) -> Parser {
        Parser::Int { min, max }
    }
}

/// Registry ids of the argument types in one protocol (`minecraft:command_argument_type`).
#[derive(Clone, Copy, Debug)]
pub struct ArgTypeIds {
    pub bool: i32,
    pub double: i32,
    pub integer: i32,
    /// Ids for a word, a quotable phrase and the rest of the line.
    pub strings: [i32; 3],
    /// One id for all strings, followed by which kind it is (up to 26.3).
    pub string_kind: bool,
}

impl ArgTypeIds {
    pub fn load(data: &mc_data::VersionData) -> Result<Self, String> {
        let id = |short: &str| {
            // The name of brigadier's types changed twice; the reports use all three.
            [
                format!("brigadier:{short}"),
                format!("minecraft:brigadier:{short}"),
                format!("minecraft:{short}"),
            ]
            .iter()
            .find_map(|n| data.static_id("minecraft:command_argument_type", n))
        };
        let need = |short: &str| id(short).ok_or_else(|| format!("command argument type {short} missing"));
        // 26.4 has a type for each kind of string.
        let (strings, string_kind) = match id("string") {
            Some(string) => ([string; 3], true),
            None => (
                [need("word")?, need("quoted_string")?, need("greedy_string")?],
                false,
            ),
        };
        Ok(Self {
            bool: need("bool")?,
            double: need("double")?,
            integer: need("integer")?,
            strings,
            string_kind,
        })
    }
}

#[derive(Clone, Debug)]
enum Kind {
    Root,
    Literal(String),
    Argument {
        name: String,
        parser: Parser,
        ask_server: bool,
    },
}

#[derive(Clone, Debug)]
struct Node<H> {
    kind: Kind,
    children: Vec<NodeId>,
    exec: Option<H>,
    redirect: Option<NodeId>,
    /// Permission bits the player must all hold to see and use the node (0 = everyone).
    requires: u64,
    /// Sent as "restricted" (1.21.6+): Paper marks nodes whose requirement fails for a
    /// source without permissions — every node with a requirement, including player-only.
    restricted: bool,
}

/// A parsed argument value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i32),
    Double(f64),
    Str(String),
}

/// A successful parse: the handler of the last node and the arguments by name.
#[derive(Clone, Debug)]
pub struct Parsed<H> {
    pub handler: H,
    pub args: Vec<(String, Value)>,
}

impl<H> Parsed<H> {
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.args.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }
    pub fn str(&self, name: &str) -> &str {
        match self.get(name) {
            Some(Value::Str(s)) => s,
            _ => "",
        }
    }
    pub fn int(&self, name: &str) -> Option<i32> {
        match self.get(name) {
            Some(Value::Int(i)) => Some(*i),
            _ => None,
        }
    }
    pub fn double(&self, name: &str) -> Option<f64> {
        match self.get(name) {
            Some(Value::Double(d)) => Some(*d),
            _ => None,
        }
    }
    pub fn bool(&self, name: &str) -> Option<bool> {
        match self.get(name) {
            Some(Value::Bool(b)) => Some(*b),
            _ => None,
        }
    }
}

/// `CommandSyntaxException`: a translatable message and where in the input it happened.
#[derive(Clone, Debug, PartialEq)]
pub struct SyntaxError {
    pub message: Box<Component>,
    pub input: String,
    /// Byte offset into `input` (always on a char boundary).
    pub cursor: usize,
}

impl SyntaxError {
    fn new(key: &str, with: Vec<Component>, input: &str, cursor: usize) -> Self {
        Self {
            message: Box::new(Component::translatable(key, with)),
            input: input.to_owned(),
            cursor,
        }
    }

    /// Paper's failure message: red raw message, then a gray context line ending in
    /// `<--[HERE]` that suggests `/command` when clicked.
    pub fn to_component(&self, command: &str) -> Component {
        let input = &self.input;
        let min = self.cursor.min(input.len());
        let before: Vec<char> = input[..min].chars().collect();
        let mut ctx = Component::empty()
            .color(Named::Gray)
            .click(ClickEvent::SuggestCommand(format!("/{command}")));
        if before.len() > 10 {
            ctx = ctx.append(Component::text("..."));
        }
        let tail: String = before[before.len().saturating_sub(10)..].iter().collect();
        ctx = ctx.append(Component::text(tail));
        if min < input.len() {
            ctx = ctx.append(Component::text(&input[min..]).color(Named::Red).underlined(true));
        }
        ctx = ctx.append(
            Component::translatable("command.context.here", vec![])
                .color(Named::Red)
                .italic(true),
        );
        Component::empty()
            .color(Named::Red)
            .append((*self.message).clone())
            .append(Component::text("\n"))
            .append(ctx)
    }
}

/// One tab-completion query for an `ask_server` argument node.
pub struct SuggestQuery<'a, H> {
    pub node: NodeId,
    pub name: &'a str,
    /// Handler of the node (Bukkit-style commands: the command itself).
    pub handler: Option<H>,
    /// Arguments parsed before this node.
    pub args: &'a [(String, Value)],
    /// Text of this argument up to the cursor.
    pub remaining: &'a str,
}

/// Completion answer: `start..start+length` (UTF-16 units) of the request text is replaced by
/// a match.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Suggestions {
    pub start: usize,
    pub length: usize,
    pub matches: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct CommandTree<H> {
    nodes: Vec<Node<H>>,
}

impl<H: Copy> Default for CommandTree<H> {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------- parse state

#[derive(Clone)]
struct Ctx {
    /// Parsed nodes with their (start, end) byte ranges.
    nodes: Vec<(NodeId, usize, usize)>,
    args: Vec<(String, Value)>,
    /// Start of this context (0, or where a redirect began).
    start: usize,
    command_node: Option<NodeId>,
}

impl Ctx {
    fn end(&self) -> usize {
        self.nodes.last().map_or(self.start, |n| n.2)
    }
}

struct ParseResult {
    ctx: Ctx,
    cursor: usize,
    errors: Vec<SyntaxError>,
}

fn allowed_unquoted(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+')
}

fn allowed_number(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '.' | '-')
}

/// Clients index the request text in UTF-16 units (Java string positions), not bytes.
fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `com.mojang.brigadier.StringReader` over a byte cursor.
struct Reader<'a> {
    s: &'a str,
    pos: usize,
}

impl<'a> Reader<'a> {
    fn can_read(&self, n: usize) -> bool {
        self.s[self.pos..].chars().nth(n - 1).is_some()
    }
    fn peek(&self) -> Option<char> {
        self.s[self.pos..].chars().next()
    }
    fn skip(&mut self) {
        if let Some(c) = self.peek() {
            self.pos += c.len_utf8();
        }
    }
    fn err(&self, key: &str, with: Vec<Component>) -> SyntaxError {
        SyntaxError::new(key, with, self.s, self.pos)
    }
    fn read_while(&mut self, f: impl Fn(char) -> bool) -> &'a str {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if !f(c) {
                break;
            }
            self.pos += c.len_utf8();
        }
        &self.s[start..self.pos]
    }
    fn read_unquoted(&mut self) -> &'a str {
        self.read_while(allowed_unquoted)
    }
    fn read_number(&mut self, expected: &str) -> Result<&'a str, SyntaxError> {
        let n = self.read_while(allowed_number);
        if n.is_empty() {
            return Err(self.err(expected, vec![]));
        }
        Ok(n)
    }
    fn read_int(&mut self) -> Result<i32, SyntaxError> {
        let start = self.pos;
        let n = self.read_number("parsing.int.expected")?;
        n.parse::<i32>().map_err(|_| {
            self.pos = start;
            self.err("parsing.int.invalid", vec![Component::text(n)])
        })
    }
    fn read_double(&mut self) -> Result<f64, SyntaxError> {
        let start = self.pos;
        let n = self.read_number("parsing.double.expected")?;
        // Java's Double.parseDouble accepts what Rust does for [0-9.-]+, except a lone ".".
        n.parse::<f64>().map_err(|_| {
            self.pos = start;
            self.err("parsing.double.invalid", vec![Component::text(n)])
        })
    }
    fn read_quoted_until(&mut self, term: char) -> Result<String, SyntaxError> {
        let mut out = String::new();
        let mut escaped = false;
        while let Some(c) = self.peek() {
            self.skip();
            if escaped {
                if c == term || c == '\\' {
                    out.push(c);
                    escaped = false;
                } else {
                    self.pos -= c.len_utf8();
                    return Err(self.err("parsing.quote.escape", vec![Component::text(c.to_string())]));
                }
            } else if c == '\\' {
                escaped = true;
            } else if c == term {
                return Ok(out);
            } else {
                out.push(c);
            }
        }
        Err(self.err("parsing.quote.expected.end", vec![]))
    }
    fn read_string(&mut self) -> Result<String, SyntaxError> {
        match self.peek() {
            None => Ok(String::new()),
            Some(q @ ('"' | '\'')) => {
                self.skip();
                self.read_quoted_until(q)
            }
            Some(_) => Ok(self.read_unquoted().to_owned()),
        }
    }
    fn read_bool(&mut self) -> Result<bool, SyntaxError> {
        let start = self.pos;
        let v = self.read_string()?;
        if v.is_empty() {
            return Err(self.err("parsing.bool.expected", vec![]));
        }
        match v.as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => {
                self.pos = start;
                Err(self.err("parsing.bool.invalid", vec![Component::text(v)]))
            }
        }
    }
}

fn num(v: impl ToString) -> Component {
    Component::text(v.to_string())
}

fn parse_argument(r: &mut Reader<'_>, p: Parser) -> Result<Value, SyntaxError> {
    let start = r.pos;
    Ok(match p {
        Parser::Bool => Value::Bool(r.read_bool()?),
        Parser::Int { min, max } => {
            let v = r.read_int()?;
            if v < min {
                r.pos = start;
                return Err(r.err("argument.integer.low", vec![num(min), num(v)]));
            }
            if v > max {
                r.pos = start;
                return Err(r.err("argument.integer.big", vec![num(max), num(v)]));
            }
            Value::Int(v)
        }
        Parser::Double { min, max } => {
            let v = r.read_double()?;
            if v < min {
                r.pos = start;
                return Err(r.err("argument.double.low", vec![num(min), num(v)]));
            }
            if v > max {
                r.pos = start;
                return Err(r.err("argument.double.big", vec![num(max), num(v)]));
            }
            Value::Double(v)
        }
        Parser::Word => Value::Str(r.read_unquoted().to_owned()),
        Parser::Phrase => Value::Str(r.read_string()?),
        Parser::Greedy => {
            let rest = r.s[r.pos..].to_owned();
            r.pos = r.s.len();
            Value::Str(rest)
        }
    })
}

impl<H: Copy> CommandTree<H> {
    pub fn new() -> Self {
        Self {
            nodes: vec![Node {
                kind: Kind::Root,
                children: Vec::new(),
                exec: None,
                redirect: None,
                requires: 0,
                restricted: false,
            }],
        }
    }

    fn add(&mut self, parent: NodeId, kind: Kind) -> NodeId {
        // Brigadier merges children with the same name.
        let name = match &kind {
            Kind::Literal(n) | Kind::Argument { name: n, .. } => n.clone(),
            Kind::Root => unreachable!(),
        };
        if let Some(&id) = self.nodes[parent]
            .children
            .iter()
            .find(|&&c| self.name(c) == name)
        {
            return id;
        }
        let id = self.nodes.len();
        self.nodes.push(Node {
            kind,
            children: Vec::new(),
            exec: None,
            redirect: None,
            requires: 0,
            restricted: false,
        });
        self.nodes[parent].children.push(id);
        id
    }

    fn name(&self, id: NodeId) -> &str {
        match &self.nodes[id].kind {
            Kind::Root => "",
            Kind::Literal(n) | Kind::Argument { name: n, .. } => n,
        }
    }

    pub fn literal(&mut self, parent: NodeId, name: &str) -> NodeId {
        self.add(parent, Kind::Literal(name.to_owned()))
    }

    pub fn argument(&mut self, parent: NodeId, name: &str, parser: Parser) -> NodeId {
        self.add(
            parent,
            Kind::Argument {
                name: name.to_owned(),
                parser,
                ask_server: false,
            },
        )
    }

    pub fn executes(&mut self, node: NodeId, handler: H) -> NodeId {
        self.nodes[node].exec = Some(handler);
        node
    }

    /// The node (and so its subtree) needs all of `bits`; also marks it restricted.
    pub fn requires(&mut self, node: NodeId, bits: u64) -> NodeId {
        self.nodes[node].requires |= bits;
        self.nodes[node].restricted = true;
        node
    }

    /// Marks a node restricted without a permission (Paper: player-only requirements).
    pub fn restricted(&mut self, node: NodeId) -> NodeId {
        self.nodes[node].restricted = true;
        node
    }

    /// Completions for this argument come from the server (`minecraft:ask_server`).
    pub fn ask_server(&mut self, node: NodeId) -> NodeId {
        if let Kind::Argument { ask_server, .. } = &mut self.nodes[node].kind {
            *ask_server = true;
        }
        node
    }

    pub fn redirect(&mut self, node: NodeId, target: NodeId) -> NodeId {
        self.nodes[node].redirect = Some(target);
        node
    }

    /// A Bukkit-style command as Paper exposes it: `label` (and each alias) executable,
    /// with an executable greedy `args` argument completed by the server.
    pub fn legacy(&mut self, labels: &[&str], handler: H, requires: u64) {
        for l in labels {
            let lit = self.literal(ROOT, l);
            self.executes(lit, handler);
            let args = self.argument(lit, "args", Parser::Greedy);
            self.executes(args, handler);
            self.ask_server(args);
            if requires != 0 {
                self.requires(lit, requires);
            }
        }
    }

    fn can_use(&self, id: NodeId, perms: u64) -> bool {
        let r = self.nodes[id].requires;
        perms & r == r
    }

    /// Root labels visible to a player (for `/help`-like listings and tests).
    pub fn roots(&self, perms: u64) -> Vec<&str> {
        self.nodes[ROOT]
            .children
            .iter()
            .filter(|&&c| self.can_use(c, perms))
            .map(|&c| self.name(c))
            .collect()
    }

    // ------------------------------------------------------------ packet

    /// The `commands` packet for a player holding `perms`, with argument ids of one protocol.
    pub fn packet(&self, perms: u64, ids: &ArgTypeIds) -> Commands {
        let mut index = vec![usize::MAX; self.nodes.len()];
        let mut order = Vec::new();
        let mut queue = std::collections::VecDeque::from([ROOT]);
        index[ROOT] = 0;
        order.push(ROOT);
        while let Some(id) = queue.pop_front() {
            let n = &self.nodes[id];
            for &c in n.children.iter().chain(n.redirect.iter()) {
                if index[c] == usize::MAX && self.can_use(c, perms) {
                    index[c] = order.len();
                    order.push(c);
                    queue.push_back(c);
                }
            }
        }
        let nodes = order
            .iter()
            .map(|&id| {
                let n = &self.nodes[id];
                let mut flags = match n.kind {
                    Kind::Root => 0,
                    Kind::Literal(_) => 1,
                    Kind::Argument { .. } => 2,
                };
                if n.exec.is_some() {
                    flags |= 0x04;
                }
                if n.restricted {
                    flags |= 0x20;
                }
                let (name, parser, suggestions) = match &n.kind {
                    Kind::Root => (None, None, None),
                    Kind::Literal(l) => (Some(l.clone()), None, None),
                    Kind::Argument {
                        name,
                        parser,
                        ask_server,
                    } => (
                        Some(name.clone()),
                        Some(encode_parser(*parser, ids)),
                        ask_server.then(|| "minecraft:ask_server".to_owned()),
                    ),
                };
                CommandNode {
                    flags,
                    children: n
                        .children
                        .iter()
                        .filter(|&&c| index[c] != usize::MAX)
                        .map(|&c| index[c] as i32)
                        .collect(),
                    redirect: n
                        .redirect
                        .filter(|&r| index[r] != usize::MAX)
                        .map(|r| index[r] as i32),
                    name,
                    parser,
                    suggestions,
                }
            })
            .collect();
        Commands { nodes, root: 0 }
    }

    // ------------------------------------------------------------ parsing

    fn relevant(&self, node: NodeId, r: &Reader<'_>) -> Vec<NodeId> {
        let n = &self.nodes[node];
        let has_literals = n
            .children
            .iter()
            .any(|&c| matches!(self.nodes[c].kind, Kind::Literal(_)));
        if has_literals {
            let rest = &r.s[r.pos..];
            let word = rest.split(' ').next().unwrap_or("");
            if let Some(&lit) = n
                .children
                .iter()
                .find(|&&c| matches!(&self.nodes[c].kind, Kind::Literal(l) if l == word))
            {
                return vec![lit];
            }
        }
        n.children
            .iter()
            .copied()
            .filter(|&c| matches!(self.nodes[c].kind, Kind::Argument { .. }))
            .collect()
    }

    fn parse_child(&self, child: NodeId, r: &mut Reader<'_>, ctx: &mut Ctx) -> Result<(), SyntaxError> {
        let start = r.pos;
        match &self.nodes[child].kind {
            Kind::Root => unreachable!(),
            Kind::Literal(l) => {
                let rest = &r.s[r.pos..];
                let ok =
                    rest.starts_with(l.as_str()) && rest[l.len()..].chars().next().is_none_or(|c| c == ' ');
                if !ok {
                    return Err(r.err("command.unknown.argument", vec![]));
                }
                r.pos += l.len();
            }
            Kind::Argument { name, parser, .. } => {
                let v = parse_argument(r, *parser)?;
                ctx.args.push((name.clone(), v));
            }
        }
        ctx.nodes.push((child, start, r.pos));
        if r.can_read(1) && r.peek() != Some(' ') {
            return Err(r.err("command.expected.separator", vec![]));
        }
        Ok(())
    }

    fn parse_nodes(&self, node: NodeId, input: &str, cursor: usize, so_far: &Ctx, perms: u64) -> ParseResult {
        let mut errors = Vec::new();
        let mut potentials: Vec<ParseResult> = Vec::new();
        let probe = Reader {
            s: input,
            pos: cursor,
        };
        for child in self.relevant(node, &probe) {
            if !self.can_use(child, perms) {
                continue;
            }
            let mut ctx = so_far.clone();
            let mut r = Reader {
                s: input,
                pos: cursor,
            };
            if let Err(e) = self.parse_child(child, &mut r, &mut ctx) {
                errors.push(e);
                continue;
            }
            ctx.command_node = self.nodes[child].exec.is_some().then_some(child);
            let redirect = self.nodes[child].redirect;
            if r.can_read(if redirect.is_none() { 2 } else { 1 }) {
                r.skip();
                if let Some(target) = redirect {
                    let child_ctx = Ctx {
                        nodes: Vec::new(),
                        args: ctx.args.clone(),
                        start: r.pos,
                        command_node: None,
                    };
                    let mut res = self.parse_nodes(target, input, r.pos, &child_ctx, perms);
                    // Flattened: the redirected context's nodes and command win.
                    let mut merged = ctx;
                    merged.nodes.extend(res.ctx.nodes);
                    merged.args = res.ctx.args;
                    merged.command_node = res.ctx.command_node;
                    res.ctx = merged;
                    return res;
                }
                potentials.push(self.parse_nodes(child, input, r.pos, &ctx, perms));
            } else {
                potentials.push(ParseResult {
                    ctx,
                    cursor: r.pos,
                    errors: Vec::new(),
                });
            }
        }
        if potentials.is_empty() {
            return ParseResult {
                ctx: so_far.clone(),
                cursor,
                errors,
            };
        }
        // Stable sort: fully consumed first, then without errors.
        potentials.sort_by_key(|p| (p.cursor < input.len(), !p.errors.is_empty()));
        potentials.swap_remove(0)
    }

    fn parse_raw(&self, input: &str, start: usize, perms: u64) -> ParseResult {
        let ctx = Ctx {
            nodes: Vec::new(),
            args: Vec::new(),
            start,
            command_node: None,
        };
        self.parse_nodes(ROOT, input, start, &ctx, perms)
    }

    /// Parses a command line (without the leading `/`) the way `Commands.performCommand` does.
    pub fn parse(&self, input: &str, perms: u64) -> Result<Parsed<H>, SyntaxError> {
        let res = self.parse_raw(input, 0, perms);
        if res.cursor < input.len() {
            if res.errors.len() == 1 {
                return Err(res.errors.into_iter().next().unwrap_or_else(|| unreachable!()));
            }
            let key = if res.ctx.nodes.is_empty() {
                "command.unknown.command"
            } else {
                "command.unknown.argument"
            };
            return Err(SyntaxError::new(key, vec![], input, res.cursor));
        }
        match res.ctx.command_node.and_then(|n| self.nodes[n].exec) {
            Some(handler) => Ok(Parsed {
                handler,
                args: res.ctx.args,
            }),
            None => Err(SyntaxError::new(
                "command.unknown.command",
                vec![],
                input,
                res.cursor,
            )),
        }
    }

    // ------------------------------------------------------------ suggestions

    /// Completions for a request text (with or without the leading `/`), cursor at the end,
    /// as `CommandDispatcher.getCompletionSuggestions`. `custom` answers `ask_server` nodes
    /// with (offset into `remaining`, candidates).
    pub fn suggest(
        &self,
        text: &str,
        perms: u64,
        mut custom: impl FnMut(SuggestQuery<'_, H>) -> (usize, Vec<String>),
    ) -> Suggestions {
        let start0 = usize::from(text.starts_with('/'));
        let res = self.parse_raw(text, start0, perms);
        let cursor = text.len();
        let ctx = &res.ctx;
        // findSuggestionContext(cursor)
        let (parent, start) = if ctx.end() < cursor {
            match ctx.nodes.last() {
                Some(&(n, _, end)) => (self.nodes[n].redirect.unwrap_or(n), end + 1),
                None => (ROOT, ctx.start),
            }
        } else {
            let mut prev = ROOT;
            let mut found = None;
            for &(n, s, e) in &ctx.nodes {
                if s <= cursor && cursor <= e {
                    found = Some((prev, s));
                    break;
                }
                prev = n;
            }
            found.unwrap_or((prev, ctx.start))
        };
        let start = start.min(cursor);
        let truncated = &text[..cursor];
        let remaining = &truncated[start..];
        let remaining_lower = remaining.to_lowercase();
        // Args parsed before the suggestion point.
        let args: Vec<(String, Value)> = {
            let mut a = Vec::new();
            let mut k = 0;
            for &(n, s, _) in &ctx.nodes {
                if s >= start {
                    break;
                }
                if let Kind::Argument { .. } = self.nodes[n].kind {
                    a.push(ctx.args[k].clone());
                }
                if matches!(self.nodes[n].kind, Kind::Argument { .. }) {
                    k += 1;
                }
            }
            a
        };
        let mut found: Vec<(usize, String)> = Vec::new();
        for &c in &self.nodes[parent].children {
            if !self.can_use(c, perms) {
                continue;
            }
            match &self.nodes[c].kind {
                Kind::Root => {}
                Kind::Literal(l) => {
                    if l.to_lowercase().starts_with(&remaining_lower) && l != remaining {
                        found.push((start, l.clone()));
                    }
                }
                Kind::Argument {
                    name,
                    parser,
                    ask_server,
                } => {
                    if *ask_server {
                        let (off, list) = custom(SuggestQuery {
                            node: c,
                            name,
                            handler: self.nodes[c].exec,
                            args: &args,
                            remaining,
                        });
                        let off = off.min(remaining.len());
                        let sub = &remaining[off..];
                        for m in list {
                            if m != sub {
                                found.push((start + off, m));
                            }
                        }
                    } else if *parser == Parser::Bool {
                        for b in ["true", "false"] {
                            if b.starts_with(&remaining_lower) && b != remaining {
                                found.push((start, b.to_owned()));
                            }
                        }
                    }
                }
            }
        }
        if found.is_empty() {
            return Suggestions {
                start: utf16_len(text),
                length: 0,
                matches: Vec::new(),
            };
        }
        // Suggestions.create: common range, expand, dedupe, sort ignoring case.
        let lo = found.iter().map(|f| f.0).min().unwrap_or(cursor);
        let mut matches: Vec<String> = found
            .into_iter()
            .map(|(s, m)| {
                if s == lo {
                    m
                } else {
                    format!("{}{m}", &text[lo..s])
                }
            })
            .collect();
        matches.sort_by_key(|m| m.to_lowercase());
        matches.dedup();
        Suggestions {
            start: utf16_len(&text[..lo]),
            length: utf16_len(&text[lo..cursor]),
            matches,
        }
    }
}

fn encode_parser(p: Parser, ids: &ArgTypeIds) -> (i32, Vec<u8>) {
    use mc_proto::buf::Writer;
    let mut out = Vec::new();
    let id = match p {
        Parser::Bool => ids.bool,
        Parser::Int { min, max } => {
            let flags = u8::from(min != i32::MIN) | (u8::from(max != i32::MAX) << 1);
            out.put_u8(flags);
            if min != i32::MIN {
                out.put_i32(min);
            }
            if max != i32::MAX {
                out.put_i32(max);
            }
            ids.integer
        }
        Parser::Double { min, max } => {
            let flags = u8::from(min != -f64::MAX) | (u8::from(max != f64::MAX) << 1);
            out.put_u8(flags);
            if min != -f64::MAX {
                out.put_f64(min);
            }
            if max != f64::MAX {
                out.put_f64(max);
            }
            ids.double
        }
        Parser::Word | Parser::Phrase | Parser::Greedy => {
            let kind = match p {
                Parser::Word => 0,
                Parser::Phrase => 1,
                _ => 2,
            };
            if ids.string_kind {
                out.put_varint(kind);
            }
            ids.strings[kind as usize]
        }
    };
    (id, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum H {
        Bridge,
        Join,
        Timer,
        Msg,
        Staff,
    }

    const STAFF: u64 = 1;

    fn tree() -> CommandTree<H> {
        let mut t = CommandTree::new();
        let b = t.literal(ROOT, "bridge");
        t.executes(b, H::Bridge);
        let j = t.literal(b, "join");
        let what = t.argument(j, "what", Parser::Word);
        t.executes(what, H::Join);
        let timer = t.literal(b, "timer");
        let target = t.argument(timer, "target", Parser::Word);
        let secs = t.argument(target, "seconds", Parser::int_min(0));
        t.executes(secs, H::Timer);
        t.legacy(&["msg", "tell"], H::Msg, 0);
        let s = t.literal(ROOT, "staff");
        t.executes(s, H::Staff);
        t.requires(s, STAFF);
        t
    }

    fn err_key(e: &SyntaxError) -> String {
        match &e.message.content {
            mc_text::Content::Translatable { key, .. } => key.clone(),
            mc_text::Content::Text(t) | mc_text::Content::PlayerHead { fallback: t, .. } => t.clone(),
        }
    }

    #[test]
    fn parses_literals_and_arguments() {
        let t = tree();
        let p = t.parse("bridge join solo", 0).unwrap();
        assert_eq!(p.handler, H::Join);
        assert_eq!(p.str("what"), "solo");
        let p = t.parse("bridge timer arena1 30", 0).unwrap();
        assert_eq!((p.handler, p.int("seconds")), (H::Timer, Some(30)));
        let p = t.parse("tell Bob hi there", 0).unwrap();
        assert_eq!((p.handler, p.str("args")), (H::Msg, "Bob hi there"));
        assert_eq!(t.parse("msg", 0).unwrap().handler, H::Msg);
    }

    #[test]
    fn errors_match_brigadier() {
        let t = tree();
        let e = t.parse("nope", 0).unwrap_err();
        assert_eq!((err_key(&e).as_str(), e.cursor), ("command.unknown.command", 0));
        let e = t.parse("bridge foo", 0).unwrap_err();
        assert_eq!((err_key(&e).as_str(), e.cursor), ("command.unknown.argument", 7));
        let e = t.parse("bridge join", 0).unwrap_err();
        assert_eq!((err_key(&e).as_str(), e.cursor), ("command.unknown.command", 11));
        let e = t.parse("bridge timer a -5", 0).unwrap_err();
        assert_eq!((err_key(&e).as_str(), e.cursor), ("argument.integer.low", 15));
        let e = t.parse("bridge timer a x", 0).unwrap_err();
        assert_eq!((err_key(&e).as_str(), e.cursor), ("parsing.int.expected", 15));
        let e = t.parse("bridge timer a 5x", 0).unwrap_err();
        assert_eq!(
            (err_key(&e).as_str(), e.cursor),
            ("command.expected.separator", 16)
        );
        // Permission: invisible and unusable without the bit.
        assert_eq!(
            err_key(&t.parse("staff", 0).unwrap_err()),
            "command.unknown.command"
        );
        assert_eq!(t.parse("staff", STAFF).unwrap().handler, H::Staff);
    }

    #[test]
    fn failure_component_has_context() {
        let t = tree();
        let e = t.parse("bridge timer arena1 -5", 0).unwrap_err();
        let plain = e.to_component("bridge timer arena1 -5").plain();
        assert_eq!(plain, "argument.integer.low\n...er arena1 -5command.context.here");
    }

    #[test]
    fn suggestions() {
        let t = tree();
        let none = |_: SuggestQuery<'_, H>| (0, vec![]);
        let s = t.suggest("/br", 0, none);
        assert_eq!((s.start, s.length, s.matches), (1, 2, vec!["bridge".to_owned()]));
        let s = t.suggest("/bridge ", 0, none);
        assert_eq!(
            (s.start, s.matches),
            (8, vec!["join".to_owned(), "timer".to_owned()])
        );
        assert!(t.suggest("/st", 0, none).matches.is_empty());
        // Bukkit-style: last word replaced.
        let s = t.suggest("/msg hello B", 0, |q| {
            let off = q.remaining.rfind(' ').map_or(0, |i| i + 1);
            (off, vec!["Bob".into(), "Bill".into()])
        });
        assert_eq!(
            (s.start, s.length, s.matches),
            (11, 1, vec!["Bill".to_owned(), "Bob".to_owned()])
        );
    }

    #[test]
    fn suggestion_range_counts_utf16_units() {
        let t = tree();
        let bob = |q: SuggestQuery<'_, H>| {
            let off = q.remaining.rfind(' ').map_or(0, |i| i + 1);
            (off, vec!["Bob".to_owned()])
        };
        // "/msg 안녕 😀 B": the last word starts at UTF-16 index 11 (byte 17).
        let s = t.suggest("/msg 안녕 😀 B", 0, bob);
        assert_eq!((s.start, s.length, s.matches), (11, 1, vec!["Bob".to_owned()]));
        let s = t.suggest("/msg 안녕 😀 B", 0, |_| (0, vec![]));
        assert_eq!((s.start, s.length), (12, 0));
    }

    #[test]
    fn string_arguments_have_their_own_types_since_26_4() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        for v in mc_proto::ProtocolVersion::ALL {
            let d = mc_data::VersionData::load(&data, v.number()).unwrap();
            let ids = ArgTypeIds::load(&d).unwrap();
            let sent: Vec<_> = [Parser::Word, Parser::Phrase, Parser::Greedy]
                .map(|p| encode_parser(p, &ids))
                .into();
            if v.number() < 778 {
                let id = sent[0].0;
                assert_eq!(sent, [(id, vec![0]), (id, vec![1]), (id, vec![2])], "{v:?}");
            } else {
                let types = &d.static_ids["minecraft:command_argument_type"];
                for (sent, name) in sent.iter().zip(["word", "quoted_string", "greedy_string"]) {
                    assert_eq!(*sent, (types[&format!("minecraft:{name}")], vec![]), "{v:?}");
                }
            }
        }
    }

    #[test]
    fn packet_filters_by_permission() {
        let t = tree();
        let ids = ArgTypeIds {
            bool: 0,
            double: 2,
            integer: 3,
            strings: [5; 3],
            string_kind: true,
        };
        let open = t.packet(0, &ids);
        let staff = t.packet(STAFF, &ids);
        assert_eq!(staff.nodes.len(), open.nodes.len() + 1);
        let int = open
            .nodes
            .iter()
            .find(|n| n.name.as_deref() == Some("seconds"))
            .unwrap();
        assert_eq!(int.parser, Some((3, vec![1, 0, 0, 0, 0])));
        let args = open
            .nodes
            .iter()
            .find(|n| n.name.as_deref() == Some("args"))
            .unwrap();
        assert_eq!(args.suggestions.as_deref(), Some("minecraft:ask_server"));
    }
}
