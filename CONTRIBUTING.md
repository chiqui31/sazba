# Development

The library is in `src`, the Python package in `python`. To build and install the package in a
virtual environment, and run every test:

```
pip install maturin
maturin develop --release --extras test,lint
cargo test
pytest python/tests
```

It takes Rust 1.85 or later.

## Use from Rust

The Python classes mirror the types of the Rust library. To use it, add it from its repository:

```
cargo add sazba --git https://github.com/chiqui31/sazba
```

`cargo doc --open` shows its documentation, which starts with an example.
