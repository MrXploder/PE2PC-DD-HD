pe2_tools="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export RUSTUP_HOME="$pe2_tools/rustup" CARGO_HOME="$pe2_tools/cargo"
export PATH="$pe2_tools/cargo/bin:$pe2_tools/sysroot/usr/bin:$PATH"
export LD_LIBRARY_PATH="$pe2_tools/sysroot/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export CC=clang CXX=clang++ CC_i686_pc_windows_msvc=clang-cl CXX_i686_pc_windows_msvc=clang-cl
export CARGO_TARGET_I686_PC_WINDOWS_MSVC_LINKER=lld-link
export INCLUDE="$pe2_tools/windows-sdk/crt/include;$pe2_tools/windows-sdk/sdk/include/ucrt;$pe2_tools/windows-sdk/sdk/include/shared;$pe2_tools/windows-sdk/sdk/include/um"
export LIB="$pe2_tools/windows-sdk/crt/lib/x86;$pe2_tools/windows-sdk/sdk/lib/um/x86;$pe2_tools/windows-sdk/sdk/lib/ucrt/x86"
export CFLAGS_i686_pc_windows_msvc="/imsvc$pe2_tools/windows-sdk/crt/include /imsvc$pe2_tools/windows-sdk/sdk/include/ucrt /imsvc$pe2_tools/windows-sdk/sdk/include/shared /imsvc$pe2_tools/windows-sdk/sdk/include/um"
export CXXFLAGS_i686_pc_windows_msvc="$CFLAGS_i686_pc_windows_msvc"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=clang
