using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using Microsoft.Win32;

namespace Sealify
{
    internal static partial class Package
    {
        internal static string InstalledDirectory()
        {
            string path = Registry.GetValue(UninstallKey, "InstallLocation", null) as string;
            return String.IsNullOrWhiteSpace(path) ? null : path;
        }

        internal static bool HasShortcut()
        {
            object saved = Registry.GetValue(UninstallKey, "DesktopShortcut", null);
            if (saved is int) return (int)saved > 0;
            return File.Exists(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), "Sealify.lnk"));
        }

        internal static bool LoadBuiltinPlaylists()
        {
            object saved = Registry.GetValue(UninstallKey, "LoadBuiltinPlaylists", null);
            return !(saved is int) || (int)saved != 0;
        }

        private static string ShortcutName(string key)
        {
            object value = Registry.GetValue(UninstallKey, key, null);
            if (!(value is int) || (int)value <= 0) return null;
            return (int)value == 1 ? "Sealify" : "Sealify (" + value + ")";
        }

        private static string CompletionMessage(bool desktop)
        {
            string menu = ShortcutName("MenuShortcut");
            string desk = ShortcutName("DesktopShortcut");
            if (menu == "Sealify" && desktop && desk == menu)
                return "Ярлыки Sealify добавлены на рабочий стол и в меню «Пуск».";
            if (menu == "Sealify" && !desktop && desk == null)
                return "Sealify установлен. Плеер можно открыть из меню «Пуск».";
            string message = menu == null ? "Ярлык в меню «Пуск» создать не удалось."
                : "В меню «Пуск»: «" + menu + "».";
            if (desktop)
                message += desk == null ? " Ярлык на рабочем столе создать не удалось."
                    : " На рабочем столе: «" + desk + "».";
            else if (desk != null) message += " Не удалось убрать ярлык с рабочего стола.";
            if (menu == null && (!desktop || desk == null)) message += " Откройте Sealify.exe из папки установки.";
            return message;
        }

        internal static bool HasRuntime()
        {
            const string client = @"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
            foreach (var root in new[] { @"HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\", @"HKEY_CURRENT_USER\SOFTWARE\" })
            {
                Version version;
                if (System.Version.TryParse(Registry.GetValue(root + client, "pv", null) as string, out version)
                    && version.Major > 0) return true;
            }
            return false;
        }

        private static int RunEmbedded(string name, string arguments, Action started = null)
        {
            string temp = Path.Combine(Path.GetTempPath(), "Sealify-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(temp);
            string path = Path.Combine(temp, name);
            try
            {
                using (var input = Assembly.GetExecutingAssembly().GetManifestResourceStream(name))
                using (var output = new FileStream(path, FileMode.CreateNew, FileAccess.Write))
                    input.CopyTo(output);
                using (var process = Process.Start(new ProcessStartInfo(path, arguments) {
                    WorkingDirectory = temp, UseShellExecute = false }))
                {
                    if (started != null) started();
                    if (name == "MicrosoftEdgeWebview2Setup.exe" && !process.WaitForExit(10 * 60 * 1000))
                        throw new InvalidOperationException("Установка WebView2 занимает больше 10 минут. Дождитесь её завершения и повторите попытку.");
                    process.WaitForExit();
                    return process.ExitCode;
                }
            }
            finally
            {
                try { File.Delete(path); Directory.Delete(temp); }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
        }

        internal enum Stage { WebView2, LyricsSync, Player, Unpacking }

        private static bool CanReinstall(string directory)
        {
            if (!Directory.Exists(directory)) return true;
            string[] entries = Directory.GetFileSystemEntries(directory);
            if (entries.Length == 0) return true;
            string data = Path.Combine(directory, "SealifyData");
            if (entries.Length != 1 || !String.Equals(entries[0], data, StringComparison.OrdinalIgnoreCase)
                || !Directory.Exists(data) || (File.GetAttributes(data) & FileAttributes.ReparsePoint) != 0)
                return false;
            FileInfo marker = new FileInfo(Path.Combine(data, ".sealify-v1"));
            return marker.Exists && (marker.Attributes & FileAttributes.ReparsePoint) == 0 && marker.Length == 0;
        }

        internal static string Install(string directory, bool desktop, bool playlists, bool lyrics, IProgress<Stage> status)
        {
            if (directory.Length > 210 || !directory.EndsWith(@"\Sealify", StringComparison.OrdinalIgnoreCase)
                || directory.StartsWith(@"\\") || !Path.IsPathRooted(directory) || Path.GetFullPath(directory) != directory)
                throw new InvalidOperationException("Выберите более короткий путь на локальном диске.");

            string existing = InstalledDirectory();
            if (existing != null && !String.Equals(existing, directory, StringComparison.OrdinalIgnoreCase))
                throw new InvalidOperationException("Папка Sealify изменилась. Откройте установщик заново.");
            if (existing == null && !CanReinstall(directory))
                throw new InvalidOperationException("В выбранной папке уже есть файлы. Выберите другую папку, чтобы сохранить их.");

            if (!HasRuntime())
            {
                status.Report(Stage.WebView2);
                RunEmbedded("MicrosoftEdgeWebview2Setup.exe", "/silent /install");
                if (!HasRuntime())
                    throw new InvalidOperationException("Не удалось установить Microsoft WebView2. Проверьте подключение к интернету и попробуйте ещё раз.");
            }
            WithLyrics(directory, lyrics, status, () => InstallPlayer(directory, desktop, playlists, lyrics, status));
            return CompletionMessage(desktop);
        }

        private static void InstallPlayer(string directory, bool desktop, bool playlists, bool lyrics, IProgress<Stage> status)
        {
            status.Report(Stage.Player);
            string options = (desktop ? "/Desktop " : "") + (playlists ? "" : "/NoBuiltinPlaylists ")
                + (lyrics ? "/LyricsSync " : "");
            int result = RunEmbedded("Package.exe", options + "/D=" + directory,
                () => status.Report(Stage.Unpacking));
            if (result == 10)
                throw new InvalidOperationException("Не удалось заменить файлы. Закройте Sealify и повторите установку.");
            if (result != 0 || !File.Exists(Path.Combine(directory, "Sealify.exe")) || InstalledDirectory() != directory)
                throw new InvalidOperationException("Не удалось установить плеер. Проверьте свободное место и права записи в папку.");
            if (LoadBuiltinPlaylists() != playlists)
                throw new InvalidOperationException("Не удалось сохранить выбор готовых плейлистов. Повторите установку.");
            if (!Object.Equals(Registry.GetValue(UninstallKey, "LyricsSync", null), lyrics ? 1 : 0))
                throw new InvalidOperationException("Не удалось сохранить выбор LyricsSync. Повторите установку.");
        }
    }
}
