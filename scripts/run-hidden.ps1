# Runs a program on a separate, invisible Windows desktop, so the windows that a
# test opens never appear over the user's work or take the keyboard focus.
#   powershell -File scripts/run-hidden.ps1 -Exe <path> [-Seconds 240] [-WorkDir <folder>]
# Environment variables are inherited. Everything it started is stopped at the end.
# The exit code is the program's, or 124 when the time ran out.
param([Parameter(Mandatory)][string]$Exe, [int]$Seconds = 240, [string]$WorkDir = (Get-Location).Path)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System; using System.ComponentModel; using System.Runtime.InteropServices;
public static class HiddenDesktop {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct SI { public int cb; public string r1, desktop, title; public int x, y, w, h, cw, ch, fill, flags; public short show, r2; public IntPtr r3, i, o, e; }
  [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr process, thread; public int pid, tid; }
  [StructLayout(LayoutKind.Sequential)] struct LIMITS { public long a, b; public uint flags; public UIntPtr min, max; public uint active; public UIntPtr affinity; public uint priority, scheduling; public ulong i1, i2, i3, i4, i5, i6; public UIntPtr m1, m2, m3, m4; }
  [DllImport("user32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateDesktopW(string name, IntPtr device, IntPtr mode, int flags, uint access, IntPtr security);
  [DllImport("user32")] static extern bool CloseDesktop(IntPtr desktop);
  [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CreateProcessW(string app, string cmd, IntPtr pa, IntPtr ta, bool inherit, uint flags, IntPtr env, string dir, ref SI si, out PI pi);
  [DllImport("kernel32", SetLastError = true)] static extern IntPtr CreateJobObjectW(IntPtr security, IntPtr name);
  [DllImport("kernel32", SetLastError = true)] static extern bool SetInformationJobObject(IntPtr job, int kind, ref LIMITS info, int size);
  [DllImport("kernel32", SetLastError = true)] static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
  [DllImport("kernel32")] static extern bool TerminateProcess(IntPtr process, uint code);
  [DllImport("kernel32")] static extern uint ResumeThread(IntPtr thread);
  [DllImport("kernel32")] static extern uint WaitForSingleObject(IntPtr handle, uint ms);
  [DllImport("kernel32")] static extern bool GetExitCodeProcess(IntPtr process, out uint code);
  [DllImport("kernel32")] static extern bool CloseHandle(IntPtr handle);
  static void Check(bool ok) { if (!ok) throw new Win32Exception(Marshal.GetLastWin32Error()); }
  public static int Run(string exe, string dir, int seconds) {
    string name = "zeph-test-" + System.Diagnostics.Process.GetCurrentProcess().Id;
    IntPtr desktop = CreateDesktopW(name, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero); Check(desktop != IntPtr.Zero);
    IntPtr job = CreateJobObjectW(IntPtr.Zero, IntPtr.Zero); Check(job != IntPtr.Zero);
    try {
      var limits = new LIMITS { flags = 0x2000 }; // kill on close
      Check(SetInformationJobObject(job, 9, ref limits, Marshal.SizeOf(limits)));
      var si = new SI { desktop = "winsta0\\" + name }; si.cb = Marshal.SizeOf(si); PI pi;
      Check(CreateProcessW(exe, null, IntPtr.Zero, IntPtr.Zero, false, 4, IntPtr.Zero, dir, ref si, out pi)); // suspended
      try {
        if (!AssignProcessToJobObject(job, pi.process)) { int e = Marshal.GetLastWin32Error(); TerminateProcess(pi.process, 1); throw new Win32Exception(e); }
        ResumeThread(pi.thread);
        if (WaitForSingleObject(pi.process, (uint)seconds * 1000) != 0) return 124;
        uint code; GetExitCodeProcess(pi.process, out code); return unchecked((int)code);
      } finally { CloseHandle(pi.thread); CloseHandle(pi.process); }
    } finally { CloseHandle(job); CloseDesktop(desktop); }
  }
}
'@
exit [HiddenDesktop]::Run((Resolve-Path -LiteralPath $Exe).Path, (Resolve-Path -LiteralPath $WorkDir).Path, $Seconds)
