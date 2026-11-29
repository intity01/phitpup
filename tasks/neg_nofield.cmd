@echo off
rem Negative control for "cargo xtask e2e nofield": the same check against
rem PhitPup as it was before this task (commit a375c18) must fail, saying
rem a bubble was shown.
setlocal
set ROOT=%~dp0..
set NEG=%ROOT%\target-neg
if not exist "%NEG%\src\Cargo.toml" (
  mkdir "%NEG%\src" 2>nul
  pushd "%NEG%\src" || exit /b 3
  git -C "%ROOT%" archive a375c18 | tar -x || exit /b 3
  popd
)
cargo build --release -p phitpup --manifest-path "%NEG%\src\Cargo.toml" --target-dir "%NEG%\target" || exit /b 3
cargo xtask e2e nofield --exe "%NEG%\target\release\phitpup.exe"
