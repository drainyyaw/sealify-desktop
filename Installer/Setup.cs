using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Forms = System.Windows.Forms;

namespace Sealify
{
    public partial class Setup : Window
    {
        private enum Step { Welcome, Options, Installing, Complete, Failed }
        private static readonly string[] Jokes = {
            "Воруем ваши данные…",
            "Качаем RAT и уничтожаем вашу никчомную защиту…",
            "Практикуем боллсмеш методику…",
            "Байтим дебилов в чате ксививайда…",
            "Троллим твою бабку…",
            "Пытаем батю найнвишеса…"
        };
        private readonly DispatcherTimer jokeTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(2.5) };
        private int jokeIndex = new Random().Next(Jokes.Length);
        private Step step;
        private readonly string installed = Package.InstalledDirectory();
        private string directory;

        [STAThread]
        public static void Main(string[] args)
        {
            if (args.Length > 0 && args[0] == "--update")
            {
                Environment.ExitCode = Package.Update(args);
                return;
            }
            bool first;
            using (var mutex = new Mutex(true, @"Local\app.sealify.desktop.setup", out first))
            {
                if (!first)
                {
                    MessageBox.Show("Установка Sealify уже открыта.", "Sealify");
                    return;
                }
                var app = new Application();
                app.Run(new Setup());
            }
        }

        public Setup()
        {
            InitializeComponent();
            jokeTimer.Tick += (sender, e) => NextJoke();
            Width = Math.Min(Width, SystemParameters.WorkArea.Width);
            Height = Math.Min(Height, SystemParameters.WorkArea.Height);
            Subtitle.Text = "Версия " + Package.Version + "   ·   Windows x64";
            LyricsSize.Text = "+" + Package.LyricsMB.ToString("0.#", Language.GetSpecificCulture()) + " МБ";
            if (installed != null)
            {
                Browse.Visibility = Visibility.Collapsed;
                Desktop.IsChecked = Package.HasShortcut();
                LyricsSync.IsChecked = Package.IncludeLyrics();
            }
            LyricsSync.Checked += UpdateSize;
            LyricsSync.Unchecked += UpdateSize;
            UpdateSize(null, null);
            SelectDirectory(installed ?? Path.Combine(Environment.GetFolderPath(
                Environment.SpecialFolder.LocalApplicationData), "Programs", "Sealify"));
            ShowWelcome();
            Loaded += (sender, e) => AnimateStep(true, false);
            StateChanged += (sender, e) => UpdateRecord();
            Closed += (sender, e) => {
                jokeTimer.Stop();
                Spin.BeginAnimation(RotateTransform.AngleProperty, null);
                SystemParameters.StaticPropertyChanged -= MotionChanged;
            };
            SystemParameters.StaticPropertyChanged += MotionChanged;
        }

        private void UpdateSize(object sender, RoutedEventArgs e)
        {
            bool enabled = LyricsSync.IsChecked == true;
            double size = Package.SizeMB + (enabled ? Package.LyricsMB : 0);
            DiskSpace.Text = size.ToString("0.#", Language.GetSpecificCulture()) + " МБ";
            LyricsHint.Text = !enabled && installed != null && Package.OwnsLyrics(installed)
                ? "При обновлении модуль будет удалён"
                : "Автосинхронизация текста и отделение вокала";
        }

        private void SelectDirectory(string path)
        {
            directory = path;
            Location.ToolTip = directory;
            var local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData) + "\\";
            var label = directory.StartsWith(local, StringComparison.OrdinalIgnoreCase)
                ? @"%LocalAppData%\" + directory.Substring(local.Length) : directory;
            Location.Text = label.Length <= 35 ? label : label.Substring(0, 3) + "…" + label.Substring(label.Length - 25);
            AutomationProperties.SetName(Location, directory);
        }

        private void ChooseFolder(object sender, RoutedEventArgs e)
        {
            using (var dialog = new Forms.FolderBrowserDialog())
            {
                dialog.Description = "Выберите папку. В ней будет создана папка Sealify.";
                dialog.SelectedPath = Path.GetDirectoryName(directory);
                if (dialog.ShowDialog() != Forms.DialogResult.OK) return;
                string parent = dialog.SelectedPath;
                SelectDirectory(String.Equals(Path.GetFileName(parent), "Sealify", StringComparison.OrdinalIgnoreCase)
                    ? parent : Path.Combine(parent, "Sealify"));
            }
        }

        private void ActionLabel(string text)
        {
            ActionText.Text = text;
            AutomationProperties.SetName(Primary, text);
        }

        private void SetStep(Step next)
        {
            jokeTimer.Stop();
            JokeLabel.Visibility = Visibility.Collapsed;
            bool backwards = next == Step.Welcome || step == Step.Failed;
            step = next;
            PreviousCover.ImageSource = Cover.ImageSource;
            Cover.ImageSource = new BitmapImage(new Uri("pack://application:,,,/Art/" + next + ".jpg"));
            bool busy = next == Step.Installing;
            bool start = next == Step.Welcome || next == Step.Options;
            WelcomeText.Visibility = next == Step.Welcome ? Visibility.Visible : Visibility.Collapsed;
            Options.Visibility = Back.Visibility = next == Step.Options ? Visibility.Visible : Visibility.Collapsed;
            Note.Visibility = start ? Visibility.Visible : Visibility.Collapsed;
            Status.Visibility = start ? Visibility.Collapsed : Visibility.Visible;
            Later.Visibility = start || busy ? Visibility.Collapsed : Visibility.Visible;
            Primary.Visibility = busy ? Visibility.Collapsed : Visibility.Visible;
            CloseButton.IsEnabled = !busy;
            CloseButton.Opacity = busy ? 0.35 : 1;
            Progress.Visibility = busy ? Visibility.Visible : Visibility.Collapsed;
            Progress.BeginAnimation(ProgressBar.ValueProperty, null);
            Message.BeginAnimation(OpacityProperty, null);
            CaptionOffset.BeginAnimation(TranslateTransform.YProperty, null);
            if (IsLoaded) AnimateStep(false, backwards);
            if (busy)
            {
                Progress.Value = 0;
                FillTo(6, 120);
            }
        }

        private static bool Motion
        {
            get { return SystemParameters.ClientAreaAnimation && !SystemParameters.HighContrast; }
        }

        private static DoubleAnimation Ease(double from, double to, int ms)
        {
            return new DoubleAnimation(from, to, TimeSpan.FromMilliseconds(ms)) {
                FillBehavior = FillBehavior.Stop,
                EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
            };
        }

        private void AnimateStep(bool opening, bool backwards)
        {
            bool motion = Motion;
            PageContent.BeginAnimation(OpacityProperty, motion ? Ease(0.18, 1, 215) : null);
            PageOffset.BeginAnimation(TranslateTransform.XProperty, motion ? Ease(backwards ? -16 : 16, 0, 255) : null);
            OldSleeve.BeginAnimation(OpacityProperty, motion && !opening ? Ease(1, 0, 280) : null);
            SleeveAngle.BeginAnimation(RotateTransform.AngleProperty,
                motion ? Ease(opening ? -13 : backwards ? -10 : -4, -7, 360) : null);
            double from = opening ? -86 : RecordOffset.X;
            double to = step == Step.Installing ? 34 : step == Step.Options ? 12 : 0;
            RecordOffset.X = to;
            RecordOffset.BeginAnimation(TranslateTransform.XProperty, motion ? Ease(from, to, 420) : null);
            UpdateRecord();
        }

        private void UpdateRecord()
        {
            double angle = Spin.Angle % 360;
            Spin.Angle = angle;
            bool playing = Motion && step == Step.Installing && WindowState != WindowState.Minimized;
            Spin.BeginAnimation(RotateTransform.AngleProperty, playing
                ? new DoubleAnimation(angle, angle + 360, TimeSpan.FromSeconds(3)) { RepeatBehavior = RepeatBehavior.Forever }
                : null);
        }

        private void MotionChanged(object sender, PropertyChangedEventArgs e)
        {
            if (e.PropertyName != "ClientAreaAnimation" && e.PropertyName != "HighContrast") return;
            if (!Motion)
            {
                AnimateStep(false, false);
                ArrowOffset.BeginAnimation(TranslateTransform.XProperty, null);
                ArrowOffset.X = 0;
                Progress.BeginAnimation(ProgressBar.ValueProperty, null);
                Message.BeginAnimation(OpacityProperty, null);
                CaptionOffset.BeginAnimation(TranslateTransform.YProperty, null);
            }
            else UpdateRecord();
        }

        private void MoveArrow(object sender, MouseEventArgs e)
        {
            double from = ArrowOffset.X;
            double to = Motion && Primary.IsMouseOver ? 5 : 0;
            ArrowOffset.X = to;
            ArrowOffset.BeginAnimation(TranslateTransform.XProperty, Motion ? Ease(from, to, 145) : null);
        }

        private void FillTo(double target, int milliseconds)
        {
            double from = Progress.Value;
            Progress.Value = target;
            if (Motion)
                Progress.BeginAnimation(ProgressBar.ValueProperty,
                    new DoubleAnimation(from, target, TimeSpan.FromMilliseconds(milliseconds)) {
                        FillBehavior = FillBehavior.Stop,
                        EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut }
                    });
        }

        private void NextJoke()
        {
            Message.Text = "«" + Jokes[jokeIndex] + "»";
            jokeIndex = (jokeIndex + 1) % Jokes.Length;
            if (Motion)
            {
                Message.BeginAnimation(OpacityProperty, Ease(0.15, 1, 190));
                CaptionOffset.BeginAnimation(TranslateTransform.YProperty, Ease(6, 0, 210));
            }
        }

        private void ShowStage(Package.Stage stage)
        {
            if (step != Step.Installing) return;
            if (stage == Package.Stage.WebView2)
            {
                FillTo(15, 300);
                Message.Text = "Загружаем и устанавливаем Microsoft WebView2. Это может занять несколько минут.";
                return;
            }
            if (stage == Package.Stage.LyricsSync)
            {
                FillTo(24, 350);
                Message.Text = "Распаковываем LyricsSync для работы с вокалом…";
                return;
            }
            if (stage == Package.Stage.Unpacking)
            {
                FillTo(82, 750);
                return;
            }
            FillTo(30, 180);
            JokeLabel.Visibility = Visibility.Visible;
            NextJoke();
            jokeTimer.Start();
        }

        private void ShowWelcome()
        {
            SetStep(Step.Welcome);
            Heading.Text = "Добро пожаловать\nв Sealify!";
            WelcomeText.Text = installed == null
                ? "Слушайте музыку с компьютера и из сети в одном плеере."
                : "Обновите плеер. Ваша музыка и настройки сохранятся.";
            ActionLabel("Далее");
            Note.Text = installed == null ? "Дальше — параметры установки" : "Дальше — параметры обновления";
        }

        private void ShowOptions()
        {
            SetStep(Step.Options);
            Heading.Text = installed == null ? "Установка Sealify" : "Обновление Sealify";
            ActionLabel(installed == null ? "Установить" : "Обновить");
            Note.Text = Package.HasRuntime() ? "Только для текущего пользователя"
                : "Установщик скачает Microsoft WebView2";
        }

        private void ShowStatus(Step next, string heading, string message, string action)
        {
            SetStep(next);
            Heading.Text = heading;
            Message.Text = message;
            if (action != null) ActionLabel(action);
        }

        private async void Proceed(object sender, RoutedEventArgs e)
        {
            if (step == Step.Installing) return;
            if (step == Step.Welcome || step == Step.Failed) { ShowOptions(); return; }
            if (step == Step.Complete)
            {
                try
                {
                    Process.Start(new ProcessStartInfo(Path.Combine(directory, "Sealify.exe")) {
                        WorkingDirectory = directory, UseShellExecute = false });
                    Close();
                }
                catch (Win32Exception)
                {
                    Message.Text = "Не удалось открыть плеер. Попробуйте запустить Sealify.exe из папки установки.";
                }
                return;
            }

            bool desktop = Desktop.IsChecked == true;
            bool lyrics = LyricsSync.IsChecked == true;
            ShowStatus(Step.Installing, "Установка Sealify", "Проверяем папку установки…", null);
            var status = new Progress<Package.Stage>(ShowStage);
            try
            {
                string message = await Task.Run(() => Package.Install(directory, desktop, lyrics, status));
                jokeTimer.Stop();
                FillTo(100, 220);
                if (Motion) await Task.Delay(300);
                ShowStatus(Step.Complete, "Всё готово!", message, "Запустить Sealify");
            }
            catch (Exception error)
            {
                ShowStatus(Step.Failed, "Ошибка установки", error is InvalidOperationException ? error.Message
                    : "Не удалось записать файлы. Проверьте свободное место и права доступа к папке.", "К параметрам");
            }
        }

        private void DragWindow(object sender, MouseButtonEventArgs e)
        {
            if (e.LeftButton == MouseButtonState.Pressed) DragMove();
        }

        protected override void OnClosing(CancelEventArgs e)
        {
            e.Cancel = step == Step.Installing;
            base.OnClosing(e);
        }

        private void BackToWelcome(object sender, RoutedEventArgs e)
        {
            ShowWelcome();
            Primary.Focus();
        }

        private void OnKeyDown(object sender, KeyEventArgs e) { if (e.Key == Key.Escape) Close(); }
        private void Dismiss(object sender, RoutedEventArgs e) { Close(); }
        private void Minimize(object sender, RoutedEventArgs e) { WindowState = WindowState.Minimized; }
    }
}
