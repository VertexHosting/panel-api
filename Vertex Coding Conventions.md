# Coding Conventions

*Personal and Vertex engineering philosophy*

## Overview

The coding style used across Vertex and personal projects emphasizes visual clarity, structural consistency and explicit implementation. Source code is treated as something intentionally designed, rather than merely a functional description of a program.

Readability exists at three levels:

- **Architectural:** the separation of responsibilities throughout a system.
- **Logical:** the clarity of an implementation and its execution flow.
- **Visual:** the arrangement, spacing, naming and presentation of source code.

Visual readability is particularly important in this style. A developer should be able to understand the general structure of a file before reading its implementation in detail.

## Visual hierarchy and whitespace

Blank lines establish boundaries between logically distinct operations. Closely related statements form a group, while separate responsibilities have their own visual space.

Nested expressions can benefit from multiline formatting when it makes their structure more apparent.

For example:

```rust
// Initialize application routes
let app = api::routes(
    AppState::new(pool.clone(), ids),
);

// Start the API server
let result = axum::serve(listener, app).await;
```

The whitespace and comments distinguish initialization from execution. This is a deliberate preference for visual hierarchy over compactness, subject to the language's formatting conventions.

## Function organization

Longer functions are often organized into logical stages. Sequential workflows, such as application startup, installation and provisioning, may use numbered section comments.

```rust
async fn main() -> Result<()> {
    // 1. Load configuration
    let config = Config::load()?;

    // 2. Connect to PostgreSQL
    let pool = db::connect(&config).await?;

    // 3. Initialize services
    let services = Services::new(pool.clone());

    // 4. Initialize application routes
    let app = api::routes(
        AppState::new(services),
    );

    // 5. Start the API server
    serve(config.api_host, app).await?;

    Ok(())
}
```

This layout makes the execution sequence apparent at a glance. Cleanup, error handling and return values may likewise form distinct visual groups.

Function length alone is not a measure of quality. Extraction into smaller functions is most useful when those functions represent independent responsibilities.

## Structural consistency

Equivalent files share a predictable declaration order. The location of an input type, error enum or implementation should be familiar to someone who has read another module of the same kind.

A typical service module follows this arrangement:

1. Imports
2. Constants, where applicable
3. Input types
4. Output types, where applicable
5. Error types
6. Service types and implementation
7. Private helpers
8. Tests

```rust
use crate::state::AppState;

#[derive(Debug)]
pub struct Input {
    pub name: String,
}

#[derive(Debug)]
pub struct Output {
    pub id: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Invalid name")]
    InvalidName,
}

pub async fn execute(
    state: &AppState,
    input: Input,
) -> Result<Output, Error> {
    todo!()
}
```

The precise order may vary between projects or module categories. The important property is consistency: equivalent modules should not arbitrarily reverse the order of their declarations. Unnecessary sections are simply absent.

## Naming

Naming is part of the structural identity of a codebase. Equivalent concepts have equivalent names, regardless of the file in which they appear.

Operation-specific modules may use scoped names such as `Input`, `Output` and `Error`, with descriptive aliases where useful to external callers. Other projects may use fully qualified names such as `CreateInstanceInput` and `CreateInstanceError`.

Both approaches are valid; arbitrarily alternating between them introduces unnecessary cognitive friction. Database, API and service terminology also remains consistent where it describes the same concept. Distinct responsibilities, however, may warrant distinct names and types.

Language-specific casing conventions and meaningful identifiers form the basis of naming throughout the codebase.

## Comments and documentation

Comments have two primary purposes: establishing visual landmarks and communicating information that the code alone does not readily convey.

Section comments describe the stages of a workflow. Explanatory comments document intent, constraints, security assumptions and non-obvious behavior. For example:

```rust
// Prevent a second installer from modifying the guest concurrently.
```

A comment such as `// Clone pool` above `pool.clone()` contributes little because the statement already communicates that information.

Public documentation describes contracts and behavior. Its value depends on accuracy and relevance rather than sheer quantity.

## Implementation style

The preferred implementation style is explicit, straightforward and idiomatic. Compact expressions and abstractions are valuable when they improve understanding, but brevity is not an objective in itself.

In Rust, this philosophy is reflected in typed errors, meaningful domain types, explicit cloning where shared ownership requires it, and deliberate error propagation. Type inference remains useful wherever the inferred type is readily apparent. Fallible production paths generally use structured error handling rather than unnecessary panics.

Dependencies are evaluated according to their practical value. Established security primitives are preferable to custom implementations, while speculative abstractions and unnecessary dependencies add complexity without a corresponding benefit.

## Architectural principles

Vertex projects generally separate transport, business logic, persistence and external integrations. HTTP handlers deal with requests and responses, services represent business operations, database modules encapsulate persistence, and external clients communicate with other systems. Startup and dependency initialization belong to the composition root.

The exact architecture depends on the project. Simpler applications may need fewer layers, while larger systems benefit from more explicit boundaries. Simple defaults and meaningful configurability are recurring design preferences.

## Consistency across projects

Personal projects and Vertex share the same underlying engineering philosophy. Familiar naming patterns, file layouts, whitespace and error-handling conventions make moving between projects easier.

Established conventions are valuable because they reduce the number of decisions a developer must make while reading code. Changes to those conventions are most worthwhile when they provide a concrete improvement, rather than introducing a different style for its own sake.

## Quality and trade-offs

Visual consistency complements correctness, security, performance and maintainability; it does not replace them. Formatting, linting and testing remain important aspects of engineering quality.

A visually elegant implementation can still be incorrect. Conversely, correct code can be unnecessarily difficult to navigate. The objective is to achieve both functional quality and a presentation that makes the implementation immediately understandable.

The central philosophy is that source code should be intentionally designed, not merely functional. Clarity, predictability and consistency are qualities of the code itself, not just of the software it produces.
