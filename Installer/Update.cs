using System;
using System.Diagnostics;
using System.IO;
using System.Security.Cryptography;
using System.Threading;
using Microsoft.Win32;

namespace Sealify
{
    internal static partial class Package
    {
#if UPDATE_ONLY
        [STAThread]
        public static int Main(string[] args) { return Update(args); }
#endif

        private static bool SamePath(string a, string b)
        {
            return String.Equals(a, b, StringComparison.OrdinalIgnoreCase);
        }

        private static bool MatchesPlayer(string file, string version)
        {
            if ((File.GetAttributes(file) & FileAttributes.ReparsePoint) != 0) return false;
            var info = FileVersionInfo.GetVersionInfo(file);
            return info.ProductName == "Sealify" && info.FileDescription == "Sealify" && info.ProductVersion == version;
        }

        private static bool WaitForPlayer(int pid, string target)
        {
            try
            {
                using (var player = Process.GetProcessById(pid))
                {
                    if (!player.HasExited && !SamePath(player.MainModule.FileName, target)) return false;
                    return player.WaitForExit(30000);
                }
            }
            catch (ArgumentException) { return true; }
            catch (InvalidOperationException) { return true; }
        }

        private static void Restart(string target)
        {
            using (var player = Process.Start(new ProcessStartInfo(target) {
                WorkingDirectory = Path.GetDirectoryName(target), UseShellExecute = false }))
            {
                if (player == null || (player.WaitForExit(4000) && player.ExitCode != 0))
                    throw new IOException("Sealify startup failed");
            }
        }

        private static void ReplacePlayer(string target, string previous, bool restart)
        {
            string directory = Path.GetDirectoryName(target);
            string location = InstalledDirectory();
            bool installed = location != null && SamePath(target, Path.Combine(location, "Sealify.exe"));
            bool lyrics = installed && Object.Equals(Registry.GetValue(UninstallKey, "LyricsSync", null), 1);
            object oldHash = Registry.GetValue(UninstallKey, "LyricsHash", null);
            bool modelsChanged = lyrics && !Object.Equals(oldHash, LyricsHash);
#if UPDATE_ONLY
            if (modelsChanged) throw new InvalidOperationException("Full package required");
#endif
            string stage = Path.Combine(directory, ".sealify-" + Guid.NewGuid().ToString("N"));
            string next = Path.Combine(stage, "Sealify.exe");
            string backup = Path.Combine(stage, "previous.exe");
            string remove = Path.Combine(directory, "Uninstall.exe");
            string oldRemove = Path.Combine(stage, "previous-uninstall.exe");
            Directory.CreateDirectory(stage);
            try
            {
                if (RunEmbedded("Package.exe", "/StageUpdate /D=" + stage) != 0 || !MatchesPlayer(next, Version))
                    throw new InvalidDataException();
                using (var input = File.OpenRead(next))
                using (var hash = SHA256.Create())
                    if (BitConverter.ToString(hash.ComputeHash(input)).Replace("-", "") != PlayerHash)
                        throw new InvalidDataException();

                Action publish = () => {
                    if (!MatchesPlayer(target, previous)) throw new InvalidOperationException();
                    File.Replace(next, target, backup);
                    try
                    {
                        if (installed)
                        {
                            if (modelsChanged) File.Replace(Path.Combine(stage, "Uninstall.exe"), remove, oldRemove);
                            Registry.SetValue(UninstallKey, "DisplayVersion", Version);
                            if (modelsChanged) Registry.SetValue(UninstallKey, "LyricsHash", LyricsHash);
                        }
                        if (restart) Restart(target);
                    }
                    catch
                    {
                        File.Replace(backup, target, null);
                        if (File.Exists(oldRemove)) File.Replace(oldRemove, remove, null);
                        if (installed)
                        {
                            Registry.SetValue(UninstallKey, "DisplayVersion", previous);
                            if (modelsChanged) Registry.SetValue(UninstallKey, "LyricsHash", oldHash ?? "");
                        }
                        throw;
                    }
                };
                if (modelsChanged) WithLyrics(directory, true, new Progress<Stage>(), publish);
                else publish();
                File.Delete(backup);
                File.Delete(oldRemove);
            }
            finally
            {
                try { File.Delete(next); File.Delete(Path.Combine(stage, "Uninstall.exe")); Directory.Delete(stage); }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
        }

        internal static int Update(string[] args)
        {
            int pid;
            System.Version previous;
            if (args.Length != 5 || args[0] != "--update" || !Int32.TryParse(args[1], out pid) || pid <= 0
                || !System.Version.TryParse(args[3], out previous) || previous >= new System.Version(Version)
                || (args[4] != "restart" && args[4] != "close")) return 2;
            string target = args[2];
            bool restart = args[4] == "restart";
            try
            {
                if (!SamePath(Path.GetFullPath(target), target) || target.StartsWith(@"\\")
                    || !target.EndsWith(".exe", StringComparison.OrdinalIgnoreCase)
                    || !WaitForPlayer(pid, target) || !MatchesPlayer(target, args[3])) return 3;
                bool first;
                using (var mutex = new Mutex(true, @"Local\app.sealify.desktop.setup", out first))
                {
                    if (!first) return 4;
                    try { ReplacePlayer(target, args[3], restart); }
                    catch
                    {
                        if (restart && MatchesPlayer(target, args[3])) Restart(target);
                        throw;
                    }
                }
                return 0;
            }
            catch (Exception) { return 5; }
        }
    }
}
