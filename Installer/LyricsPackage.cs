using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Security.Cryptography;
using Microsoft.Win32;

namespace Sealify
{
    internal static partial class Package
    {
        private const string LyricsMarker = ".sealify-lyrics-v1";
        private const string LyricsConflict = "Папка LyricsSync уже занята. Переместите её или снимите галочку установки модуля.";

        internal static bool IncludeLyrics()
        {
            return !Object.Equals(Registry.GetValue(UninstallKey, "LyricsSync", null), 0);
        }

        internal static bool OwnsLyrics(string directory)
        {
            if (!Object.Equals(Registry.GetValue(UninstallKey, "LyricsSync", null), 1)) return false;
            var folder = new DirectoryInfo(Path.Combine(directory, "LyricsSync"));
            var marker = new FileInfo(Path.Combine(folder.FullName, LyricsMarker));
            return folder.Exists && (folder.Attributes & FileAttributes.ReparsePoint) == 0
                && marker.Exists && (marker.Attributes & FileAttributes.ReparsePoint) == 0 && marker.Length == 0;
        }

        private static void CheckFolder(string directory)
        {
            if (File.Exists(directory) || (Directory.Exists(directory) &&
                (File.GetAttributes(directory) & FileAttributes.ReparsePoint) != 0))
                throw new InvalidOperationException(LyricsConflict);
        }

        private static void WithLyrics(string directory, bool enabled, IProgress<Stage> status, Action installPlayer)
        {
            bool owned = OwnsLyrics(directory);
            if (!enabled && !owned) { installPlayer(); return; }
            string folder = Path.Combine(directory, "LyricsSync");
            if (folder.Length + LyricsPathLength >= 248)
                throw new InvalidOperationException("Для LyricsSync выберите более короткий путь или снимите галочку установки модуля.");
            if (!owned && Directory.Exists(folder)) throw new InvalidOperationException(LyricsConflict);
            CheckFolder(folder);
            if (enabled) status.Report(Stage.LyricsSync);
            string temp = Path.Combine(directory, Path.GetRandomFileName());
            var files = new List<string>();
            var directories = new List<string> { folder };
            var previous = new List<int>();
            var published = new List<int>();
            bool committed = false;
            Directory.CreateDirectory(temp);
            try
            {
                using (var input = Assembly.GetExecutingAssembly().GetManifestResourceStream("LyricsSync.zip"))
                {
                    if (enabled)
                    {
                        using (var hash = SHA256.Create())
                            if (BitConverter.ToString(hash.ComputeHash(input)).Replace("-", "") != LyricsHash)
                                throw new InvalidOperationException("Архив LyricsSync повреждён. Загрузите установщик заново.");
                        input.Position = 0;
                    }
                    using (var archive = new ZipArchive(input, ZipArchiveMode.Read))
                    {
                        foreach (var entry in archive.Entries)
                        {
                            if (entry.Name.Length == 0) continue;
                            string path = Path.GetFullPath(Path.Combine(folder, entry.FullName));
                            if (!path.StartsWith(folder + "\\", StringComparison.OrdinalIgnoreCase)) throw new InvalidDataException();
                            for (string parent = Path.GetDirectoryName(path); !directories.Contains(parent); parent = Path.GetDirectoryName(parent))
                            {
                                CheckFolder(parent);
                                directories.Add(parent);
                            }
                            if (enabled)
                            {
                                using (var source = entry.Open())
                                using (var output = new FileStream(Path.Combine(temp, "new" + files.Count), FileMode.CreateNew, FileAccess.Write))
                                {
                                    source.CopyTo(output);
                                    if (output.Length != entry.Length) throw new InvalidDataException();
                                }
                            }
                            files.Add(path);
                        }
                    }
                }
                if (enabled) File.Create(Path.Combine(temp, "new" + files.Count)).Dispose();
                files.Add(Path.Combine(folder, LyricsMarker));
                for (int i = 0; i < files.Count; i++)
                {
                    string file = files[i];
                    if (owned && File.Exists(file))
                    {
                        File.Move(file, Path.Combine(temp, "old" + i));
                        previous.Add(i);
                    }
                    if (enabled)
                    {
                        Directory.CreateDirectory(Path.GetDirectoryName(file));
                        File.Move(Path.Combine(temp, "new" + i), file);
                        published.Add(i);
                    }
                }
                installPlayer();
                committed = true;
            }
            finally
            {
                if (!committed)
                {
                    foreach (int i in published) File.Delete(files[i]);
                    foreach (int i in previous) File.Move(Path.Combine(temp, "old" + i), files[i]);
                }
                // Never recursively delete LyricsSync: it can contain the user's own files.
                if (committed ? !enabled : !owned)
                {
                    directories.Sort((a, b) => b.Length.CompareTo(a.Length));
                    foreach (string path in directories)
                    {
                        try { Directory.Delete(path); }
                        catch (IOException) { }
                        catch (UnauthorizedAccessException) { }
                    }
                }
                try { Directory.Delete(temp, true); }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
        }
    }
}
