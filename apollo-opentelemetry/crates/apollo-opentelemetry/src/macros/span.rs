/// Creates a new span using a [`SpanBuilder`].
///
/// This macro provides a concise syntax for creating spans with optional
/// attributes and span kind, using the OpenTelemetry SpanBuilder internally.
///
/// By default, the instrumentation scope is the calling crate (via
/// [`default_instrumentation_scope!`]). You can override this by providing
/// an explicit `&InstrumentationScope` as the first argument.
///
/// # Syntax
///
/// The general form is:
///
/// ```text
/// span!([scope,] name [, kind: K] [, attrs...] [, body])
/// ```
///
/// Where:
/// - `scope` - Optional `&'static InstrumentationScope`. If omitted, uses calling crate's scope.
/// - `name` - Span name (string literal or expression)
/// - `kind: K` - Optional span kind (e.g., `kind: SpanKind::Server`)
/// - `attrs...` - Optional attributes as `"key" = value` pairs
/// - `body` - Optional body: `|| { }`, `move || { }`, `async { }`, or `async move { }`
///
/// Without a body, returns the span for manual lifetime management. With a body,
/// the span is active for the duration of the closure/async block.
///
/// [`default_instrumentation_scope!`]: crate::default_instrumentation_scope
///
/// # Examples
///
/// ## Synchronous code
///
/// ```
/// use opentelemetry::trace::SpanKind;
/// use apollo_opentelemetry::span;
///
/// # fn do_work() {}
/// # fn do_more_work() {}
/// # fn execute_query() {}
/// // Closure form - span is automatically active for the closure
/// span!("process-request", || {
///     do_work();
///     do_more_work();
/// });
///
/// // Or manage the span lifetime manually
/// fn process_request() {
///     let _span = span!("process-request");
///     // Span is active until dropped at end of scope
/// }
///
/// // With kind and attributes
/// span!("db-query", kind: SpanKind::Client, "db.system" = "postgresql", || {
///     execute_query();
/// });
///
/// // Move closure - captures variables by value
/// let data = String::from("payload");
/// let result = span!("process", move || {
///     data  // `data` is moved into the closure
/// });
/// ```
///
/// ## Async code
///
/// Use the async block form for async code:
///
/// ```
/// use apollo_opentelemetry::span;
///
/// # async fn do_work() {}
/// async fn handle_request() {
///     span!("handle-request", async {
///         // Context is active across all await points
///         do_work().await;
///     }).await;
/// }
/// ```
///
/// ## Spawned tasks
///
/// The async block form returns a Future, making it composable with
/// `tokio::spawn()`, `select!`, `join!`, etc. Context is automatically
/// captured when the span is created:
///
/// ```
/// use apollo_opentelemetry::span;
///
/// # async fn do_background_work() {}
/// # async fn parent_task() {
/// span!("parent", async {
///     // Spawn a child task - context is captured at span creation
///     tokio::spawn(span!("child", async {
///         do_background_work().await;
///     })).await.unwrap();
/// }).await;
/// # }
/// ```
///
/// ## Dynamic span names
///
/// Span names can be expressions (variables, function calls, `format!`, etc.):
///
/// ```
/// use apollo_opentelemetry::span;
///
/// let name = String::from("dynamic-span");
/// span!(name, || {
///     // work
/// });
///
/// let id = 42;
/// span!(format!("request-{}", id), || {
///     // work
/// });
/// ```
///
/// ## Optional attributes
///
/// Attributes can be optional - if the value is `None`, the attribute is skipped:
///
/// ```
/// use apollo_opentelemetry::span;
///
/// let user_id: Option<i64> = Some(42);
/// span!("request", "user.id" = user_id);
/// ```
///
/// ## Automatic span status from Result
///
/// Closure and async block forms automatically set span status based on the return value:
///
/// - `Result::Ok(_)` → span status set to `Ok`
/// - `Result::Err(e)` → span status set to `Error` with the error message
/// - Non-`Result` types → span status unchanged
///
/// ```
/// use apollo_opentelemetry::span;
///
/// # fn do_work() -> Result<(), String> { Ok(()) }
/// fn process() -> Result<(), String> {
///     span!("process", || {
///         do_work()?;
///         Ok(())
///     })
/// }
/// ```
///
/// Custom `Result` type aliases work as well:
///
/// ```
/// use apollo_opentelemetry::span;
///
/// # struct Data;
/// type MyResult<T> = Result<T, Box<dyn std::error::Error>>;
///
/// fn fetch() -> MyResult<Data> { Ok(Data) }
/// fn query() -> MyResult<Data> {
///     span!("db-query", || {
///         fetch() // Status set based on Ok/Err
///     })
/// }
/// ```
///
/// [`SpanBuilder`]: opentelemetry::trace::SpanBuilder
#[macro_export]
macro_rules! span {
    // ============ Public API: Default tracer ============

    // Return span - literal name
    ($name:literal) => {{
        let tracer = $crate::__span_impl!(@tracer);
        $crate::__span_impl!(@build tracer, $name)
    }};
    // Return span - expression name
    ($name:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        $crate::__span_impl!(@build_expr tracer, $name)
    }};
    ($name:literal, kind: $kind:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        $crate::__span_impl!(@build tracer, $name, kind: $kind)
    }};
    ($name:expr, kind: $kind:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        $crate::__span_impl!(@build_expr tracer, $name, kind: $kind)
    }};
    ($name:literal, $($key:literal = $value:expr),+ $(,)?) => {{
        let tracer = $crate::__span_impl!(@tracer);
        $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+)
    }};
    ($name:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        let tracer = $crate::__span_impl!(@tracer);
        $crate::__span_impl!(@build_expr tracer, $name, attrs: $($key = $value),+)
    }};
    ($name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        let tracer = $crate::__span_impl!(@tracer);
        $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+)
    }};
    ($name:expr, kind: $kind:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        let tracer = $crate::__span_impl!(@tracer);
        $crate::__span_impl!(@build_expr tracer, $name, kind: $kind, attrs: $($key = $value),+)
    }};

    // Sync closure - literal name
    ($name:literal, || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name);
        $crate::__span_impl!(@sync span, || $body)
    }};
    // Sync closure - expression name
    ($name:expr, || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name);
        $crate::__span_impl!(@sync span, || $body)
    }};
    ($name:literal, move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name);
        $crate::__span_impl!(@sync span, move || $body)
    }};
    ($name:expr, move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name);
        $crate::__span_impl!(@sync span, move || $body)
    }};
    ($name:literal, kind: $kind:expr, || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind);
        $crate::__span_impl!(@sync span, || $body)
    }};
    ($name:expr, kind: $kind:expr, || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind);
        $crate::__span_impl!(@sync span, || $body)
    }};
    ($name:literal, kind: $kind:expr, move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind);
        $crate::__span_impl!(@sync span, move || $body)
    }};
    ($name:expr, kind: $kind:expr, move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind);
        $crate::__span_impl!(@sync span, move || $body)
    }};
    ($name:literal, $($key:literal = $value:expr),+ , || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, || $body)
    }};
    ($name:expr, $($key:literal = $value:expr),+ , || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, || $body)
    }};
    ($name:literal, $($key:literal = $value:expr),+ , move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, move || $body)
    }};
    ($name:expr, $($key:literal = $value:expr),+ , move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, move || $body)
    }};
    ($name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ , || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, || $body)
    }};
    ($name:expr, kind: $kind:expr, $($key:literal = $value:expr),+ , || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, || $body)
    }};
    ($name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ , move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, move || $body)
    }};
    ($name:expr, kind: $kind:expr, $($key:literal = $value:expr),+ , move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, move || $body)
    }};

    // Async block - literal name
    ($name:literal, async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    // Async block - expression name
    ($name:expr, async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($name:literal, async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
    ($name:expr, async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
    ($name:literal, kind: $kind:expr, async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($name:expr, kind: $kind:expr, async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($name:literal, kind: $kind:expr, async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
    ($name:expr, kind: $kind:expr, async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
    ($name:literal, $($key:literal = $value:expr),+ , async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($name:expr, $($key:literal = $value:expr),+ , async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($name:literal, $($key:literal = $value:expr),+ , async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
    ($name:expr, $($key:literal = $value:expr),+ , async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
    ($name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ , async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($name:expr, kind: $kind:expr, $($key:literal = $value:expr),+ , async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ , async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
    ($name:expr, kind: $kind:expr, $($key:literal = $value:expr),+ , async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};

    // ============ Public API: Explicit scope ============
    // Note: Expression names for explicit scope require parentheses to disambiguate
    // from attribute patterns: span!(scope, (name_expr))

    // Return span - literal name
    ($scope:expr, $name:literal) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        $crate::__span_impl!(@build tracer, $name)
    }};
    // Return span - expression name (requires parentheses)
    ($scope:expr, ($name:expr)) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        $crate::__span_impl!(@build_expr tracer, $name)
    }};
    ($scope:expr, $name:literal, kind: $kind:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        $crate::__span_impl!(@build tracer, $name, kind: $kind)
    }};
    ($scope:expr, ($name:expr), kind: $kind:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        $crate::__span_impl!(@build_expr tracer, $name, kind: $kind)
    }};
    ($scope:expr, $name:literal, $($key:literal = $value:expr),+ $(,)?) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+)
    }};
    ($scope:expr, ($name:expr), $($key:literal = $value:expr),+ $(,)?) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        $crate::__span_impl!(@build_expr tracer, $name, attrs: $($key = $value),+)
    }};
    ($scope:expr, $name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+)
    }};
    ($scope:expr, ($name:expr), kind: $kind:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        $crate::__span_impl!(@build_expr tracer, $name, kind: $kind, attrs: $($key = $value),+)
    }};

    // Sync closure - literal name
    ($scope:expr, $name:literal, || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name);
        $crate::__span_impl!(@sync span, || $body)
    }};
    // Sync closure - expression name
    ($scope:expr, ($name:expr), || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name);
        $crate::__span_impl!(@sync span, || $body)
    }};
    ($scope:expr, $name:literal, move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name);
        $crate::__span_impl!(@sync span, move || $body)
    }};
    ($scope:expr, ($name:expr), move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name);
        $crate::__span_impl!(@sync span, move || $body)
    }};
    ($scope:expr, $name:literal, kind: $kind:expr, || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind);
        $crate::__span_impl!(@sync span, || $body)
    }};
    ($scope:expr, ($name:expr), kind: $kind:expr, || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind);
        $crate::__span_impl!(@sync span, || $body)
    }};
    ($scope:expr, $name:literal, kind: $kind:expr, move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind);
        $crate::__span_impl!(@sync span, move || $body)
    }};
    ($scope:expr, ($name:expr), kind: $kind:expr, move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind);
        $crate::__span_impl!(@sync span, move || $body)
    }};
    ($scope:expr, $name:literal, $($key:literal = $value:expr),+ , || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, || $body)
    }};
    ($scope:expr, ($name:expr), $($key:literal = $value:expr),+ , || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, || $body)
    }};
    ($scope:expr, $name:literal, $($key:literal = $value:expr),+ , move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, move || $body)
    }};
    ($scope:expr, ($name:expr), $($key:literal = $value:expr),+ , move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, move || $body)
    }};
    ($scope:expr, $name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ , || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, || $body)
    }};
    ($scope:expr, ($name:expr), kind: $kind:expr, $($key:literal = $value:expr),+ , || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, || $body)
    }};
    ($scope:expr, $name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ , move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, move || $body)
    }};
    ($scope:expr, ($name:expr), kind: $kind:expr, $($key:literal = $value:expr),+ , move || $body:expr) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, move || $body)
    }};

    // Async block - literal name
    ($scope:expr, $name:literal, async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    // Async block - expression name
    ($scope:expr, ($name:expr), async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($scope:expr, $name:literal, async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
    ($scope:expr, ($name:expr), async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
    ($scope:expr, $name:literal, kind: $kind:expr, async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($scope:expr, ($name:expr), kind: $kind:expr, async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($scope:expr, $name:literal, kind: $kind:expr, async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
    ($scope:expr, ($name:expr), kind: $kind:expr, async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
    ($scope:expr, $name:literal, $($key:literal = $value:expr),+ , async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($scope:expr, ($name:expr), $($key:literal = $value:expr),+ , async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($scope:expr, $name:literal, $($key:literal = $value:expr),+ , async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
    ($scope:expr, ($name:expr), $($key:literal = $value:expr),+ , async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
    ($scope:expr, $name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ , async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($scope:expr, ($name:expr), kind: $kind:expr, $($key:literal = $value:expr),+ , async { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($scope:expr, $name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ , async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
    ($scope:expr, ($name:expr), kind: $kind:expr, $($key:literal = $value:expr),+ , async move { $($body:tt)* }) => {{
        let tracer = $crate::__span_impl!(@tracer $scope);
        let span = $crate::__span_impl!(@build_expr tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@async_move span, $($body)*)
    }};
}

/// Internal implementation macro for `span!`. Not part of the public API.
#[doc(hidden)]
#[macro_export]
macro_rules! __span_impl {
    // Get tracer - default uses crate scope
    (@tracer) => {{
        use $crate::__private::opentelemetry::trace::TracerProvider;
        $crate::__private::opentelemetry::global::tracer_provider()
            .tracer_with_scope($crate::default_instrumentation_scope!().clone())
    }};
    // Explicit scope - clone the provided scope
    (@tracer $scope:expr) => {{
        use $crate::__private::opentelemetry::trace::TracerProvider;
        $crate::__private::opentelemetry::global::tracer_provider()
            .tracer_with_scope(($scope).clone())
    }};

    // Build span - literal name
    (@build $tracer:expr, $name:literal) => {{
        $crate::__private::opentelemetry::trace::Tracer::start(&$tracer, $name)
    }};
    (@build $tracer:expr, $name:literal, kind: $kind:expr) => {{
        $crate::__private::opentelemetry::trace::Tracer::build(
            &$tracer,
            $crate::__private::opentelemetry::trace::SpanBuilder::from_name($name)
                .with_kind($kind)
        )
    }};
    (@build $tracer:expr, $name:literal, attrs: $($key:literal = $value:tt),+) => {{
        let __attrs = [$((
            $key,
            $crate::__attr_to_option!($value)
        )),+];
        $crate::__private::opentelemetry::trace::Tracer::build(
            &$tracer,
            $crate::__private::opentelemetry::trace::SpanBuilder::from_name($name)
                .with_attributes(
                    __attrs
                        .into_iter()
                        .filter_map(|(k, v)| v.map(|v| $crate::__private::opentelemetry::KeyValue::new(k, v)))
                )
        )
    }};
    (@build $tracer:expr, $name:literal, kind: $kind:expr, attrs: $($key:literal = $value:tt),+) => {{
        let __attrs = [$((
            $key,
            $crate::__attr_to_option!($value)
        )),+];
        $crate::__private::opentelemetry::trace::Tracer::build(
            &$tracer,
            $crate::__private::opentelemetry::trace::SpanBuilder::from_name($name)
                .with_kind($kind)
                .with_attributes(
                    __attrs
                        .into_iter()
                        .filter_map(|(k, v)| v.map(|v| $crate::__private::opentelemetry::KeyValue::new(k, v)))
                )
        )
    }};

    // Build span - expression name
    (@build_expr $tracer:expr, $name:expr) => {{
        $crate::__private::opentelemetry::trace::Tracer::start(&$tracer, $name)
    }};
    (@build_expr $tracer:expr, $name:expr, kind: $kind:expr) => {{
        $crate::__private::opentelemetry::trace::Tracer::build(
            &$tracer,
            $crate::__private::opentelemetry::trace::SpanBuilder::from_name($name)
                .with_kind($kind)
        )
    }};
    (@build_expr $tracer:expr, $name:expr, attrs: $($key:literal = $value:tt),+) => {{
        let __attrs = [$((
            $key,
            $crate::__attr_to_option!($value)
        )),+];
        $crate::__private::opentelemetry::trace::Tracer::build(
            &$tracer,
            $crate::__private::opentelemetry::trace::SpanBuilder::from_name($name)
                .with_attributes(
                    __attrs
                        .into_iter()
                        .filter_map(|(k, v)| v.map(|v| $crate::__private::opentelemetry::KeyValue::new(k, v)))
                )
        )
    }};
    (@build_expr $tracer:expr, $name:expr, kind: $kind:expr, attrs: $($key:literal = $value:tt),+) => {{
        let __attrs = [$((
            $key,
            $crate::__attr_to_option!($value)
        )),+];
        $crate::__private::opentelemetry::trace::Tracer::build(
            &$tracer,
            $crate::__private::opentelemetry::trace::SpanBuilder::from_name($name)
                .with_kind($kind)
                .with_attributes(
                    __attrs
                        .into_iter()
                        .filter_map(|(k, v)| v.map(|v| $crate::__private::opentelemetry::KeyValue::new(k, v)))
                )
        )
    }};

    // Wrap span in sync closure context
    // The closure is explicit, so ? returns from the closure as expected
    (@sync $span:expr, || $body:expr) => {{
        let cx = <$crate::__private::opentelemetry::Context as $crate::__private::opentelemetry::trace::TraceContextExt>::current_with_span($span);
        let _guard = cx.attach();
        #[allow(clippy::redundant_closure_call)]
        let __result = (|| $body)();
        $crate::span_result!(__result);
        __result
    }};
    (@sync $span:expr, move || $body:expr) => {{
        let cx = <$crate::__private::opentelemetry::Context as $crate::__private::opentelemetry::trace::TraceContextExt>::current_with_span($span);
        let _guard = cx.attach();
        #[allow(clippy::redundant_closure_call)]
        let __result = (move || $body)();
        $crate::span_result!(__result);
        __result
    }};

    // Wrap span in async block context
    // Uses a nested async block so ? returns from the inner block, not the outer
    (@async $span:expr, $($body:tt)*) => {{
        let cx = <$crate::__private::opentelemetry::Context as $crate::__private::opentelemetry::trace::TraceContextExt>::current_with_span($span);
        $crate::__private::opentelemetry::trace::FutureExt::with_context(
            async {
                let __result = async { $($body)* }.await;
                $crate::span_result!(__result);
                __result
            },
            cx,
        )
    }};
    (@async_move $span:expr, $($body:tt)*) => {{
        let cx = <$crate::__private::opentelemetry::Context as $crate::__private::opentelemetry::trace::TraceContextExt>::current_with_span($span);
        $crate::__private::opentelemetry::trace::FutureExt::with_context(
            async move {
                let __result = async move { $($body)* }.await;
                $crate::span_result!(__result);
                __result
            },
            cx,
        )
    }};
}

/// Converts an attribute value to `Option<Value>`.
///
/// - Literals are converted directly using `Value::from` (zero-alloc for string literals)
/// - Expressions go through `ToValue` (supports `Option<T>`, allocates for strings)
#[doc(hidden)]
#[macro_export]
macro_rules! __attr_to_option {
    // Literal - convert directly, no allocation for &'static str
    ($value:literal) => {
        Some($crate::__private::opentelemetry::Value::from($value))
    };
    // Expression - go through ToValue (supports Option<T>)
    ($value:expr) => {
        $crate::ToValue::to_value(&$value)
    };
}

/// Sets attributes on the current span.
///
/// Use this macro to add attributes to the current span from within a function
/// instrumented with `#[traced]` or within a `span!` block.
///
/// Attributes with `None` values are skipped (not added to the span).
///
/// # Syntax
///
/// ```text
/// span_attr!("key" = value)
/// span_attr!("key1" = value1, "key2" = value2)
/// ```
///
/// # Examples
///
/// ```
/// use apollo_opentelemetry::{span, span_attr};
///
/// fn process(count: i64) {
///     span!("process", || {
///         span_attr!("result.count" = count, "result.status" = "success");
///     });
/// }
/// ```
#[macro_export]
macro_rules! span_attr {
    ($($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::__private::opentelemetry::trace::{TraceContextExt as _};
        $(
            if let Some(__attr_val) = $crate::ToValue::to_value(&$value) {
                $crate::__private::opentelemetry::Context::current().span().set_attribute(
                    $crate::__private::opentelemetry::KeyValue::new($key, __attr_val),
                );
            }
        )+
    }};
}

/// Sets the current span status to error with a formatted message.
///
/// Use this to mark the current span as failed with a descriptive error message.
///
/// Note: execution will continue after this macro has been called.
///
/// # Examples
///
/// ```
/// use apollo_opentelemetry::{span, span_err};
///
/// fn process(id: u64) {
///     span!("process", || {
///         span_err!("failed to process id {}", id);
///     });
/// }
/// ```
#[macro_export]
macro_rules! span_err {
    ($($arg:tt)*) => {{
        use $crate::__private::opentelemetry::trace::{Status, TraceContextExt as _};
        $crate::__private::opentelemetry::Context::current().span().set_status(Status::error(format!($($arg)*)));
    }};
}

/// Sets the current span status to ok.
///
/// Use this to explicitly mark the current span as successful.
///
/// # Examples
///
/// ```
/// use apollo_opentelemetry::{span, span_ok};
///
/// fn process() {
///     span!("process", || {
///         span_ok!();
///     });
/// }
/// ```
#[macro_export]
macro_rules! span_ok {
    () => {{
        use $crate::__private::opentelemetry::trace::{Status, TraceContextExt as _};
        $crate::__private::opentelemetry::Context::current()
            .span()
            .set_status(Status::Ok);
    }};
}

#[cfg(test)]
mod tests {
    use apollo_opentelemetry_test::{TelemetryContext, assert_spans_snapshot};
    use opentelemetry::trace::SpanKind;

    #[test]
    fn test_span_simple() {
        let ctx = TelemetryContext::new();
        drop(span!("simple"));
        assert_spans_snapshot!(ctx, @r#"
        - name: simple
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_with_kind() {
        let ctx = TelemetryContext::new();
        drop(span!("with-kind", kind: SpanKind::Server));
        assert_spans_snapshot!(ctx, @r#"
        - name: with-kind
          span_kind: Server
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_with_attributes() {
        let ctx = TelemetryContext::new();
        drop(span!("with-attrs", "key" = "value", "count" = 42i64));
        assert_spans_snapshot!(ctx, @r#"
        - name: with-attrs
          span_kind: Internal
          is_sampled: true
          attributes:
            count: "42"
            key: value
        "#);
    }

    #[test]
    fn test_span_with_kind_and_attributes() {
        let ctx = TelemetryContext::new();
        drop(span!("full", kind: SpanKind::Client, "method" = "GET"));
        assert_spans_snapshot!(ctx, @r#"
        - name: full
          span_kind: Client
          is_sampled: true
          attributes:
            method: GET
        "#);
    }

    // ============ Expression name tests ============

    #[test]
    fn test_span_expr_name_variable() {
        let ctx = TelemetryContext::new();
        let name = String::from("expr-name");
        drop(span!(name));
        assert_spans_snapshot!(ctx, @r#"
        - name: expr-name
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_expr_name_format() {
        let ctx = TelemetryContext::new();
        let id = 42;
        drop(span!(format!("span-{}", id)));
        assert_spans_snapshot!(ctx, @r#"
        - name: span-42
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_expr_name_with_kind() {
        let ctx = TelemetryContext::new();
        let name = "dynamic-name";
        drop(span!(name.to_string(), kind: SpanKind::Server));
        assert_spans_snapshot!(ctx, @r#"
        - name: dynamic-name
          span_kind: Server
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_expr_name_with_attributes() {
        let ctx = TelemetryContext::new();
        let name = String::from("expr-attrs");
        drop(span!(name, "key" = "value"));
        assert_spans_snapshot!(ctx, @r#"
        - name: expr-attrs
          span_kind: Internal
          is_sampled: true
          attributes:
            key: value
        "#);
    }

    #[test]
    fn test_span_expr_name_closure() {
        let ctx = TelemetryContext::new();
        let name = String::from("expr-closure");
        span!(name, || {
            // work
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: expr-closure
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_span_expr_name_async() {
        let ctx = TelemetryContext::new();
        let id = 123;
        span!(format!("async-{}", id), async {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: async-123
          span_kind: Internal
          is_sampled: true
        "#);
    }

    fn test_scope() -> &'static opentelemetry::InstrumentationScope {
        static SCOPE: std::sync::LazyLock<opentelemetry::InstrumentationScope> =
            std::sync::LazyLock::new(|| {
                opentelemetry::InstrumentationScope::builder("my-component").build()
            });
        &SCOPE
    }

    #[test]
    fn test_span_with_explicit_scope() {
        let ctx = TelemetryContext::new();
        drop(span!(
            test_scope(),
            "explicit",
            kind: SpanKind::Internal,
            "key" = "value"
        ));
        assert_spans_snapshot!(ctx, @r#"
        - name: explicit
          span_kind: Internal
          is_sampled: true
          attributes:
            key: value
        "#);
    }

    #[tokio::test]
    async fn test_span_in_async() {
        let ctx = TelemetryContext::new();

        let span = span!("async-operation");
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        drop(span);

        assert_spans_snapshot!(ctx, @r#"
        - name: async-operation
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_span_context_propagation() {
        use opentelemetry::Context;
        use opentelemetry::trace::{FutureExt as _, TraceContextExt};

        let ctx = TelemetryContext::new();

        let parent_span = span!("parent");
        let parent_cx = Context::current_with_span(parent_span);

        async {
            tokio::spawn(
                async {
                    drop(span!("child"));
                }
                .with_current_context(),
            )
            .await
            .unwrap();
        }
        .with_context(parent_cx)
        .await;

        assert_spans_snapshot!(ctx, @r#"
        - name: child
          span_kind: Internal
          has_parent: true
          is_sampled: true
        - name: parent
          span_kind: Internal
          is_sampled: true
        "#);
    }

    // ============ Closure form tests ============

    #[test]
    fn test_span_closure_simple() {
        let ctx = TelemetryContext::new();
        span!("closure-simple", || {
            // work happens here
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: closure-simple
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_closure_with_kind() {
        let ctx = TelemetryContext::new();
        span!("closure-kind", kind: SpanKind::Server, || {
            // work happens here
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: closure-kind
          span_kind: Server
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_closure_with_attributes() {
        let ctx = TelemetryContext::new();
        span!("closure-attrs", "key" = "value", || {
            // work happens here
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: closure-attrs
          span_kind: Internal
          is_sampled: true
          attributes:
            key: value
        "#);
    }

    #[test]
    fn test_span_closure_with_kind_and_attributes() {
        let ctx = TelemetryContext::new();
        span!("closure-full", kind: SpanKind::Client, "method" = "GET", || {
            // work happens here
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: closure-full
          span_kind: Client
          is_sampled: true
          attributes:
            method: GET
        "#);
    }

    #[test]
    fn test_span_closure_returns_value() {
        let ctx = TelemetryContext::new();
        let result = span!("closure-return", || 42);
        assert_eq!(result, 42);
        assert_spans_snapshot!(ctx, @r#"
        - name: closure-return
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_move_closure() {
        let ctx = TelemetryContext::new();
        let value = String::from("captured");
        let result = span!("move-closure", move || {
            value // moved into closure
        });
        assert_eq!(result, "captured");
        assert_spans_snapshot!(ctx, @r#"
        - name: move-closure
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_closure_nested() {
        let ctx = TelemetryContext::new();
        span!("outer", || {
            span!("inner", || {
                // nested work
            });
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: inner
          span_kind: Internal
          has_parent: true
          is_sampled: true
        - name: outer
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_closure_with_span_event() {
        use crate::span_event;

        let ctx = TelemetryContext::new();
        span!("with-event", || {
            span_event!("something-happened");
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: with-event
          span_kind: Internal
          is_sampled: true
          events:
            - name: something-happened
        "#);
    }

    // ============ Async block form tests ============

    #[tokio::test]
    async fn test_span_async_block_simple() {
        let ctx = TelemetryContext::new();
        span!("async-simple", async {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: async-simple
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_with_kind() {
        let ctx = TelemetryContext::new();
        span!("async-kind", kind: SpanKind::Server, async {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: async-kind
          span_kind: Server
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_with_attributes() {
        let ctx = TelemetryContext::new();
        span!("async-attrs", "key" = "value", async {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: async-attrs
          span_kind: Internal
          is_sampled: true
          attributes:
            key: value
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_with_kind_and_attributes() {
        let ctx = TelemetryContext::new();
        span!("async-full", kind: SpanKind::Client, "method" = "GET", async {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: async-full
          span_kind: Client
          is_sampled: true
          attributes:
            method: GET
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_returns_value() {
        let ctx = TelemetryContext::new();
        let result = span!("async-return", async {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            42
        })
        .await;
        assert_eq!(result, 42);
        assert_spans_snapshot!(ctx, @r#"
        - name: async-return
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_nested() {
        let ctx = TelemetryContext::new();
        span!("async-outer", async {
            span!("async-inner", async {
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            })
            .await;
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: async-inner
          span_kind: Internal
          has_parent: true
          is_sampled: true
        - name: async-outer
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_span_async_move_block() {
        let ctx = TelemetryContext::new();
        let value = String::from("captured");
        let result = span!("async-move", async move {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            value // moved into async block
        })
        .await;
        assert_eq!(result, "captured");
        assert_spans_snapshot!(ctx, @r#"
        - name: async-move
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_with_span_event() {
        use crate::span_event;

        let ctx = TelemetryContext::new();
        span!("async-with-event", async {
            span_event!("async-event");
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: async-with-event
          span_kind: Internal
          is_sampled: true
          events:
            - name: async-event
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_spawned_task() {
        // Verify that spawned tasks correctly propagate context without
        // needing .with_current_context() - the macro captures context at
        // span creation time.
        let ctx = TelemetryContext::new();
        span!("parent", async {
            tokio::spawn(span!("spawned-child", async {
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            }))
            .await
            .unwrap();
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: spawned-child
          span_kind: Internal
          has_parent: true
          is_sampled: true
        - name: parent
          span_kind: Internal
          is_sampled: true
        "#);
    }

    // ============ Optional attribute tests ============

    #[test]
    fn test_span_with_optional_attribute_some() {
        let ctx = TelemetryContext::new();
        let value: Option<i64> = Some(42);
        drop(span!("opt-some", "count" = value));
        assert_spans_snapshot!(ctx, @r#"
        - name: opt-some
          span_kind: Internal
          is_sampled: true
          attributes:
            count: "42"
        "#);
    }

    #[test]
    fn test_span_with_optional_attribute_none() {
        let ctx = TelemetryContext::new();
        let value: Option<i64> = None;
        drop(span!("opt-none", "count" = value));
        assert_spans_snapshot!(ctx, @r#"
        - name: opt-none
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_with_mixed_optional_attributes() {
        let ctx = TelemetryContext::new();
        let present: Option<&str> = Some("hello");
        let absent: Option<i64> = None;
        drop(span!(
            "mixed-opts",
            "present" = present,
            "absent" = absent,
            "always" = "here"
        ));
        assert_spans_snapshot!(ctx, @r#"
        - name: mixed-opts
          span_kind: Internal
          is_sampled: true
          attributes:
            always: here
            present: hello
        "#);
    }

    // ============ span_attr! tests ============

    #[test]
    fn test_span_attr_single() {
        let ctx = TelemetryContext::new();
        span!("with-post-attr", || {
            span_attr!("post.attr" = 123i64);
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: with-post-attr
          span_kind: Internal
          is_sampled: true
          attributes:
            post.attr: "123"
        "#);
    }

    #[test]
    fn test_span_attr_multiple() {
        let ctx = TelemetryContext::new();
        span!("with-multi-attr", || {
            span_attr!("key1" = "value1", "key2" = 42i64);
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: with-multi-attr
          span_kind: Internal
          is_sampled: true
          attributes:
            key1: value1
            key2: "42"
        "#);
    }

    #[test]
    fn test_span_attr_none_skipped() {
        let ctx = TelemetryContext::new();
        span!("with-skipped-attr", || {
            span_attr!("skipped" = None::<i64>);
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: with-skipped-attr
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_attr_mixed_some_none() {
        let ctx = TelemetryContext::new();
        let present: Option<&str> = Some("hello");
        let absent: Option<i64> = None;
        span!("mixed-attr", || {
            span_attr!("present" = present, "absent" = absent, "direct" = "value");
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: mixed-attr
          span_kind: Internal
          is_sampled: true
          attributes:
            direct: value
            present: hello
        "#);
    }

    #[test]
    fn test_span_attr_trailing_comma() {
        let ctx = TelemetryContext::new();
        span!("trailing-comma", || {
            span_attr!("key" = "value",);
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: trailing-comma
          span_kind: Internal
          is_sampled: true
          attributes:
            key: value
        "#);
    }

    // ============ span_err! tests ============

    #[test]
    fn test_span_err_simple() {
        let ctx = TelemetryContext::new();
        span!("with-error", || {
            span_err!("something went wrong");
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: with-error
          span_kind: Internal
          is_sampled: true
          status: "Error { description: \"something went wrong\" }"
        "#);
    }

    #[test]
    fn test_span_err_formatted() {
        let ctx = TelemetryContext::new();
        let id = 42;
        let reason = "not found";
        span!("with-formatted-error", || {
            span_err!("failed to process id {}: {}", id, reason);
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: with-formatted-error
          span_kind: Internal
          is_sampled: true
          status: "Error { description: \"failed to process id 42: not found\" }"
        "#);
    }

    // ============ span_ok! tests ============

    #[test]
    fn test_span_ok() {
        let ctx = TelemetryContext::new();
        span!("with-ok", || {
            span_ok!();
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: with-ok
          span_kind: Internal
          is_sampled: true
          status: Ok
        "#);
    }

    // ============ span_result! (automatic status) tests ============

    #[test]
    fn test_span_closure_result_ok() {
        let ctx = TelemetryContext::new();
        let result: Result<i32, &str> = span!("result-ok", || Ok(42));
        assert_eq!(result, Ok(42));
        assert_spans_snapshot!(ctx, @r#"
        - name: result-ok
          span_kind: Internal
          is_sampled: true
          status: Ok
        "#);
    }

    #[test]
    fn test_span_closure_result_err() {
        let ctx = TelemetryContext::new();
        let result: Result<i32, &str> = span!("result-err", || Err("something failed"));
        assert_eq!(result, Err("something failed"));
        assert_spans_snapshot!(ctx, @r#"
        - name: result-err
          span_kind: Internal
          is_sampled: true
          status: "Error { description: \"something failed\" }"
        "#);
    }

    #[test]
    fn test_span_closure_non_result() {
        let ctx = TelemetryContext::new();
        let value: i32 = span!("non-result", || 42);
        assert_eq!(value, 42);
        // Non-Result types should not set span status
        assert_spans_snapshot!(ctx, @r#"
        - name: non-result
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_closure_custom_result_alias() {
        type MyResult<T> = Result<T, Box<dyn std::error::Error>>;

        let ctx = TelemetryContext::new();
        let result: MyResult<&str> = span!("custom-result", || Ok("success"));
        assert!(result.is_ok());
        assert_spans_snapshot!(ctx, @r#"
        - name: custom-result
          span_kind: Internal
          is_sampled: true
          status: Ok
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_result_ok() {
        let ctx = TelemetryContext::new();
        let result: Result<i32, &str> = span!("async-result-ok", async { Ok(42) }).await;
        assert_eq!(result, Ok(42));
        assert_spans_snapshot!(ctx, @r#"
        - name: async-result-ok
          span_kind: Internal
          is_sampled: true
          status: Ok
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_result_err() {
        let ctx = TelemetryContext::new();
        let result: Result<i32, &str> =
            span!("async-result-err", async { Err("async failure") }).await;
        assert_eq!(result, Err("async failure"));
        assert_spans_snapshot!(ctx, @r#"
        - name: async-result-err
          span_kind: Internal
          is_sampled: true
          status: "Error { description: \"async failure\" }"
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_non_result() {
        let ctx = TelemetryContext::new();
        let value: i32 = span!("async-non-result", async { 42 }).await;
        assert_eq!(value, 42);
        // Non-Result types should not set span status
        assert_spans_snapshot!(ctx, @r#"
        - name: async-non-result
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_closure_question_mark_sets_error_status() {
        fn fallible() -> Result<(), &'static str> {
            Err("inner error")
        }

        let ctx = TelemetryContext::new();
        // With explicit closure, ? returns from the closure (not parent function)
        let result: Result<(), &str> = span!("with-question-mark", || {
            fallible()?;
            Ok(())
        });
        assert_eq!(result, Err("inner error"));
        assert_spans_snapshot!(ctx, @r#"
        - name: with-question-mark
          span_kind: Internal
          is_sampled: true
          status: "Error { description: \"inner error\" }"
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_question_mark_sets_error_status() {
        async fn fallible() -> Result<(), &'static str> {
            Err("async inner error")
        }

        let ctx = TelemetryContext::new();
        let result: Result<(), &str> = span!("async-with-question-mark", async {
            fallible().await?;
            Ok(())
        })
        .await;
        assert_eq!(result, Err("async inner error"));
        // The ? operator in async block returns from the async block
        assert_spans_snapshot!(ctx, @r#"
        - name: async-with-question-mark
          span_kind: Internal
          is_sampled: true
          status: "Error { description: \"async inner error\" }"
        "#);
    }
}
