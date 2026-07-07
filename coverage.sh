#!/bin/bash
# Script to generate code coverage reports

set -e

echo "Running tests with coverage..."
cargo llvm-cov --all-features --workspace

echo ""
echo "Generating HTML coverage report..."
cargo llvm-cov --all-features --workspace --html

echo ""
echo "Coverage report generated!"
echo "Open the report at: target/llvm-cov/html/index.html"
echo ""
echo "To view the report, run:"
echo "  open target/llvm-cov/html/index.html  # macOS"
echo "  xdg-open target/llvm-cov/html/index.html  # Linux"
