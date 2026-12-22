# Vertex Coding Conventions

These are the Vertex conventions for the vPanel API.

**Use object-oriented structure and imperative control flow.** In Rust, put related data and behavior in structs and `impl` blocks. Write methods that read from top to bottom.

## Give behavior an owner

- Put operations on the type responsible for them. Use `&self` to read state, `&mut self` to change it and `self` when the operation consumes the value.
- Keep dependencies on the service that uses them. Pass request-specific data to its methods.
- Put internal steps in private methods. Use an associated function when an operation belongs to a type but needs no instance.
- Reserve free functions for entry points, framework handlers and independent utilities with no natural owner. Don’t create empty structs just to group functions.
- Use traits for a shared contract or to add behavior to an external type. Avoid speculative interfaces, factories and wrapper layers.

## Keep control flow explicit

- Use `for`, `if`, `match` and early returns for business logic. Keep validation, side effects and error paths visible.
- Use short iterator chains for simple transformations. Switch to a loop when a closure needs branching, nested chains or multiple fallible steps.
- Extract a method when it names a distinct responsibility or removes repeated logic. Keep a straightforward sequence together regardless of line count.

```rust
struct Resolver<'a> {
    package: &'a Package,
    inputs: BTreeMap<String, Input>,
}

impl Resolver<'_> {
    fn set(&mut self, key: String, raw: &str) -> Result<(), ApiError> {
        let Some(variable) = self.package.manifest().variables.get(&key) else {
            return Err(ApiError::BadRequest("Unknown blueprint variable"));
        };

        let Ok(value) = Input::from_input(variable.kind, raw) else {
            return Err(ApiError::Blueprint(format!("Invalid value for {key}")));
        };

        self.inputs.insert(key, value);
        Ok(())
    }
}
```

## Keep responsibilities separate

Follow `route → handler → service → database or external client` where applicable. Skip layers that do nothing but forward calls.

- Routes map endpoints to handlers. Handlers decode requests and build responses.
- Services enforce business rules and coordinate transactions.
- Database modules own SQL. Clients own communication with external systems.
- Startup loads configuration, creates dependencies and wires services together.

## Make files predictable

Keep equivalent modules in the same order. Omit unused sections.

1. Imports and constants
2. Input, output and error types
3. Service or domain structs
4. Implementations, with constructors and public methods before private helpers
5. Independent utilities and tests, if present

## Name things once

- Use the same feature name in `routes/`, `handlers/`, `services/` and `db/`. Use `users.rs` for the main module and `users/<topic>.rs` for a distinct responsibility. Keep ordinary CRUD together.
- Use a verb and resource for an operation. Search for `list_users` to follow one example from the route to SQL. Use a different verb when the work changes, such as `lock_user` for a row lock.
- Name the service after the resource. The `users` field holds a `UserService`. Keep one inherent implementation per service per file.
- Use `LoginRequest` for HTTP fields, `LoginInput` for service arguments, `LoginResult` for the service result and `LoginResponse` for the HTTP body. Reuse an existing type when the shapes agree. Use specific errors like `AuthError`.
- Use concrete names for side effects. `begin_admin_transaction` acquires the access lock and rechecks permissions. `record_audit_event` writes the event.

## Write for the next reader

Group related statements. Leave a blank line between stages. Use numbered comments for longer workflows when they help navigation. Place comments directly above the code they describe. Explain intent, constraints and surprising behavior. Document public contracts and failure cases.

## Reliability

Use typed errors and propagate failures with `?`. Handle expected failures without panicking. Borrow by default and clone deliberately. Prefer established security libraries, simple defaults and dependencies that solve a concrete problem.

Format and lint consistently. Verify behavior and preserve correctness, security and performance when refactoring.
