# libprojectM's build script links the static library from
# <cmake prefix>/lib, but GNUInstallDirs installs it to lib64 on Fedora and
# other RPM-based distributions. Pin the install directory to the one the
# crate reads. CMake reads this file from CMAKE_TOOLCHAIN_FILE, which
# .cargo/config.toml sets for cargo builds on every platform; `lib` is
# also the layout Windows and macOS use, so it is a no-op there.
set(CMAKE_INSTALL_LIBDIR "lib" CACHE PATH "Install path for libraries" FORCE)
