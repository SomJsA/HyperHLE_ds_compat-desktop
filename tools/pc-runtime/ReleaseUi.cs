using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Net;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;

namespace DeadSpaceUi
{
    internal static class ReleaseChannel
    {
#if R09_PRIVATE_CANDIDATE
        internal const string Repository = "SomJsA/DeadSpaceLegacy-R0.9";
        internal const string CurrentTag = "r0.9-rc1";
        internal const string ReleaseUrl = ProjectUrl + "/releases";
#else
        internal const string Repository = "SomJsA/HyperHLE_ds_compat-pc";
        internal const string CurrentTag = "20261115-r4.9-pre";
        internal const string ReleaseUrl = ProjectUrl + "/releases/latest";
#endif
        internal const string ProjectUrl = "https://github.com/" + Repository;
        internal const string ApiUrl = "https://api.github.com/repos/" + Repository + "/releases/latest";

        internal sealed class Result { internal string State, Tag; }
        private static Result FromTag(string tag)
        {
            if (String.IsNullOrWhiteSpace(tag)) return new Result { State = "invalid" };
            return Interpret(200, "{\"tag_name\":\"" + tag.Replace("\\", "\\\\").Replace("\"", "\\\"") + "\",\"draft\":false}");
        }
        private static string TagFromLocation(string location)
        {
            if (String.IsNullOrEmpty(location)) return null;
            Match match = Regex.Match(location, "/releases/tag/([^\"'/?#]+)", RegexOptions.IgnoreCase);
            return match.Success ? Uri.UnescapeDataString(match.Groups[1].Value) : null;
        }
        private static Result CheckReleasePage()
        {
            try
            {
                var request = (HttpWebRequest)WebRequest.Create(ReleaseUrl);
                request.Method = "GET"; request.UserAgent = "DeadSpace-Mobile-PC/" + CurrentTag;
                request.Timeout = 7000; request.ReadWriteTimeout = 7000; request.AllowAutoRedirect = false;
                using (var response = (HttpWebResponse)request.GetResponse())
                {
                    string tag = TagFromLocation(response.Headers["Location"]);
                    if (!String.IsNullOrEmpty(tag)) return FromTag(tag);
                    using (var stream = response.GetResponseStream())
                    using (var reader = new StreamReader(stream, Encoding.UTF8))
                    {
                        char[] buffer = new char[1024 * 1024]; int count = reader.ReadBlock(buffer, 0, buffer.Length);
                        string html = new string(buffer, 0, count);
                        tag = TagFromLocation(Regex.Match(html, "/SomJsA/HyperHLE_ds_compat-pc/releases/tag/[^\"'/?#]+", RegexOptions.IgnoreCase).Value);
                        return String.IsNullOrEmpty(tag) ? new Result { State = "invalid" } : FromTag(tag);
                    }
                }
            }
            catch (WebException error)
            {
                using (var response = error.Response as HttpWebResponse)
                {
                    string tag = response == null ? null : TagFromLocation(response.Headers["Location"]);
                    return String.IsNullOrEmpty(tag) ? new Result { State = "network" } : FromTag(tag);
                }
            }
            catch (IOException) { return new Result { State = "network" }; }
            catch (UriFormatException) { return new Result { State = "invalid" }; }
        }
        internal static Result Interpret(int code, string json)
        {
            if (code == 401 || code == 403 || code == 404) return new Result { State = "unavailable" };
            if (code != 200) return new Result { State = "network" };
            try {
                var data = new JavaScriptSerializer().DeserializeObject(json) as Dictionary<string, object>;
                object value;
                if (data == null || !data.TryGetValue("tag_name", out value) || !(value is string)) return new Result { State = "invalid" };
                string tag = (string)value;
                if (tag.Length < 1 || tag.Length > 100 || tag.IndexOfAny(new[] {'\r','\n'}) >= 0) return new Result { State = "invalid" };
                if (data.ContainsKey("draft") && Object.Equals(data["draft"], true)) return new Result { State = "invalid" };
                if (String.Equals(tag.TrimStart('v','V'), CurrentTag, StringComparison.OrdinalIgnoreCase)) return new Result { State = "current", Tag = tag };
                var before = Regex.Matches(CurrentTag, @"\d+"); var after = Regex.Matches(tag, @"\d+");
                if (before.Count == after.Count && after.Count > 0 && after[0].Value.Length == before[0].Value.Length) {
                    for (int i = 0; i < before.Count; i++) {
                        long a, b; if (!Int64.TryParse(before[i].Value, out a) || !Int64.TryParse(after[i].Value, out b)) break;
                        if (b > a) return new Result { State = "new", Tag = tag };
                        if (b < a) return new Result { State = "older", Tag = tag };
                    }
                }
                return new Result { State = "available", Tag = tag };
            } catch (ArgumentException) { return new Result { State = "invalid" }; }
        }
        internal static Result Check()
        {
            try {
                ServicePointManager.SecurityProtocol |= (SecurityProtocolType)3072;
                var request = (HttpWebRequest)WebRequest.Create(ApiUrl);
                request.Method = "GET"; request.UserAgent = "DeadSpace-Mobile-PC/" + CurrentTag;
                request.Accept = "application/vnd.github+json"; request.Timeout = 7000; request.ReadWriteTimeout = 7000;
                request.AllowAutoRedirect = false;
                using (var response = (HttpWebResponse)request.GetResponse())
                using (var stream = response.GetResponseStream())
                using (var output = new MemoryStream()) {
                    byte[] buffer = new byte[8192]; int count;
                    while ((count = stream.Read(buffer, 0, buffer.Length)) != 0) {
                        if (output.Length + count > 512 * 1024) return new Result { State = "invalid" };
                        output.Write(buffer, 0, count);
                    }
                    return Interpret((int)response.StatusCode, Encoding.UTF8.GetString(output.ToArray()));
                }
            } catch (WebException error) {
                using (var response = error.Response as HttpWebResponse)
                {
                    Result api = Interpret(response == null ? 0 : (int)response.StatusCode, "");
                    return api.State == "unavailable" ? CheckReleasePage() : api;
                }
            } catch (IOException) { return new Result { State = "network" }; }
        }
    }

    internal sealed class ProjectAboutPanel : Panel
    {
        private readonly TableLayoutPanel content = new TableLayoutPanel();
        private readonly List<Action> translations = new List<Action>();
        private readonly Label updateStatus = new Label();
        private readonly Button check = new Button();
        private ReleaseChannel.Result result;
        private bool checking, started;
        internal ProjectAboutPanel()
        {
            Tag = "explicit-bilingual"; AutoScroll = true; Dock = DockStyle.Fill;
            BackColor = Color.FromArgb(19,30,40); ForeColor = Color.FromArgb(221,232,237);
            content.Dock = DockStyle.Top; content.AutoSize = true; content.ColumnCount = 1; content.Padding = new Padding(24);
            content.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100)); Controls.Add(content);
            Add("00 关于", "00 About", 20, true);
            Add("死亡空间移动版（IOS端高清移植）", "DEAD SPACE MOBILE", 17, true);
            Add("快行动，破坏者！\r\n让我们把泰坦空间站烧成灰！", "Wake the fuck up, Vandal !\r\nWe Have a Titan Station to Burn !", 11, false);
            Add("基于 touchHLE 与 HyperHLE。项目仓库当前可能处于私有状态。", "Based on touchHLE and HyperHLE. The project repository may currently be private.", 10, false);
            Add("SomJs：项目主要开发、手柄游玩测试、骁龙 Android 设备游玩测试\r\n"+
                "lxyun_2（腹黑小喵）：超级校对、超级测试\r\nMisakaCharlotte（是的呀啊）：超级校对、超级测试\r\n"+
                "特洛克·洛克莱斯：超级检查测试\r\n天雷本雷：键鼠游玩测试、天玑 Android 设备游玩测试\r\n豆沙包里有磁：键鼠测试（顶着极低的全转储帧率）",
                "SomJs: lead development, gamepad and Snapdragon Android playtesting\r\n"+
                "lxyun_2 (腹黑小喵): extensive proofreading and testing\r\nMisakaCharlotte (是的呀啊): extensive proofreading and testing\r\n"+
                "特洛克·洛克莱斯: extensive verification and testing\r\n天雷本雷: keyboard/mouse and Dimensity Android playtesting\r\n豆沙包里有磁: keyboard/mouse testing at very low frame rates with full dumps", 10, false);
            AddLink("问题反馈 / Bug reports · DeadSpaceMobile Community", "https://github.com/SomJsA/DeadSpaceMobile-Community/issues");
            AddLink("PC 项目 / PC project", ReleaseChannel.ProjectUrl);
            AddLink("touchHLE", "https://github.com/touchHLE/touchHLE");
            AddLink("HyperHLE", "https://github.com/HyperHLE/HyperHLE");
            AddLink("SomJs · Bilibili", "https://space.bilibili.com/34237026");
            AddLink("SomJs · Reddit", "https://www.reddit.com/user/SomJs/");
            AddLink("SomJs · GitHub", "https://github.com/SomJsA");
            AddLink("死亡空间贴吧汉化组 / Dead Space Tieba translation team", "https://tieba.baidu.com/wxf/341915?kw=%E6%AD%BB%E4%BA%A1%E7%A9%BA%E9%97%B4&fr=sharewise");
            Add("原版 credits_list 制作名单保留。Dead Space 与游戏素材归 Electronic Arts 所有；各组件按各自许可证提供。", "The original credits_list is retained. Dead Space and its game assets belong to Electronic Arts; each component retains its own license.", 9, false);
#if R09_PRIVATE_CANDIDATE
            Add("当前候选 " + ReleaseChannel.CurrentTag, "Current candidate " + ReleaseChannel.CurrentTag, 13, true);
            AddLink("查看私有候选 / Open private candidates", ReleaseChannel.ReleaseUrl);
#else
            Add("检查 GitHub 更新", "GitHub updates", 13, true);
            Add("当前版本："+ReleaseChannel.CurrentTag, "Current version: "+ReleaseChannel.CurrentTag, 10, false);
            Add("R4.9 预发布 · IPA 适配表 / R4.9 prerelease · IPA compatibility matrix", "R4.9 预发布 · IPA 适配表 / R4.9 prerelease · IPA compatibility matrix", 12, true);
            Add(
                "推荐版本：1.3.34（已深度验证：第12章、移动、E交互、F念力箱、瞄准、开火、静滞）。\r\n"+
                "iPad World 1.3.11：已识别 ARMv7；开场、菜单、章节选择通过；第12章仍停在 HUD+4 world=0，局内操作未验收。\r\n"+
                "iPad 1.0.3 / build 1.3.11：同一旧 iPad profile；菜单通过，章节加载/存档入口未验收。\r\n"+
                "iPad 1.0.3 iOS 3.2：首帧、菜单、8×分辨率、资源识别通过；第12章深度操作未单独验收。\r\n"+
                "iPhone 1.0.3 / build 1.3.8：ARMv6、开场、菜单、E 输入队列和叠加层接通；第12章瞄准、开火、念力未实机验收。\r\n"+
                "World 1.0.1：可到首帧，但旧二进制记录约 707,185 次 UndefinedInstruction，判定为不稳定旧构建。\r\n"+
                "以上旧版本在全适配完成前仅建议用于测试；遇到问题请提交版本和文件指纹。",
                "Recommended: 1.3.34 (deeply verified: chapter 12, movement, E interaction, F kinesis box, aim, fire and stasis).\r\n"+
                "iPad World 1.3.11: ARMv7 profile recognized; opening, menu and chapter selection pass; chapter 12 still stops at HUD+4 world=0, so gameplay input is not accepted.\r\n"+
                "iPad 1.0.3 / build 1.3.11: shares the legacy iPad profile; menu passes, chapter loading/save entry is not accepted.\r\n"+
                "iPad 1.0.3 iOS 3.2: first frame, menu, 8x resolution and resource detection pass; chapter-12 deep input is not separately accepted.\r\n"+
                "iPhone 1.0.3 / build 1.3.8: ARMv6, opening, menu, E input queue and overlay path are connected; chapter-12 aim, fire and kinesis are not device-accepted.\r\n"+
                "World 1.0.1: reaches the first frame, but the old binary records about 707,185 UndefinedInstruction events and is considered unstable.\r\n"+
                "Use legacy editions for testing until full adaptation is complete; include the version and file fingerprints when reporting an issue.", 9, false);
            updateStatus.AutoSize = true; updateStatus.Dock = DockStyle.Top; updateStatus.Margin = new Padding(0,6,0,8); content.Controls.Add(updateStatus);
            check.AutoSize = true; check.MinimumSize = new Size(140,36); check.FlatStyle = FlatStyle.Flat; check.Click += delegate { CheckUpdates(); }; content.Controls.Add(check);
            AddLink("查看发布页 / Open releases", ReleaseChannel.ReleaseUrl);
            Add("仅提示，不自动下载或安装。私有仓库未授权时会说明无法检查。", "Notifications only; no automatic downloads or installation. Private repositories without access are reported as unavailable.", 9, false);
#endif
            content.SizeChanged += delegate { foreach (Control c in content.Controls) if (c is Label) c.MaximumSize = new Size(Math.Max(120,content.ClientSize.Width-content.Padding.Horizontal-8),0); };
            ApplyLanguage();
        }
        private void Add(string zh, string en, float size, bool bold)
        {
            var label = new Label { AutoSize = true, Dock = DockStyle.Top, Font = new Font("Microsoft YaHei UI",size,bold?FontStyle.Bold:FontStyle.Regular), Margin = new Padding(0,0,0,10) };
            translations.Add(delegate { label.Text = UiLanguage.English ? en : zh; }); content.Controls.Add(label);
        }
        private void AddLink(string title, string url)
        {
            var link = new LinkLabel { Text = title, AutoSize = true, Dock = DockStyle.Top, LinkColor = Color.FromArgb(98,218,232), Margin = new Padding(0,0,0,8) };
            link.LinkClicked += delegate { try { System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo { FileName=url, UseShellExecute=true }); } catch (System.ComponentModel.Win32Exception) { } };
            content.Controls.Add(link);
        }
        internal void ApplyLanguage()
        {
            foreach (var apply in translations) apply();
            check.Text = UiLanguage.English ? "Check for updates" : "检查更新";
            string state = checking ? "checking" : result == null ? "idle" : result.State;
            string tag = result == null ? "" : result.Tag;
            var zh = new Dictionary<string,string> { {"checking","正在检查 GitHub…"},{"idle","尚未检查更新。"},{"unavailable","无法检查：仓库未公开、缺少权限或尚无 Release。"},{"network","暂时无法连接 GitHub，请稍后重试。"},{"invalid","发布信息不可用，请打开发布页查看。"},{"current","当前版本与最新 Release 一致。"},{"older","GitHub 最新发布早于当前构建："+tag},{"new","发现更新："+tag+"。可打开发布页查看。"},{"available","发现 GitHub 发布："+tag+"；请在发布页核对版本。"} };
            var en = new Dictionary<string,string> { {"checking","Checking GitHub…"},{"idle","Updates have not been checked."},{"unavailable","Cannot check: repository is private, access is missing, or no Release is published."},{"network","Cannot connect to GitHub. Try again later."},{"invalid","Release details unavailable. Open the releases page."},{"current","This build matches the latest Release."},{"older","The latest GitHub release is older than this build: "+tag},{"new","Update available: "+tag+". Open the releases page for details."},{"available","GitHub release found: "+tag+". Check the version on the releases page."} };
            updateStatus.Text = (UiLanguage.English ? en : zh)[state];
        }
        internal void StartAutomaticCheck()
        {
#if !R09_PRIVATE_CANDIDATE
            if (started || Environment.GetEnvironmentVariable("TOUCHHLE_UPDATE_CHECK")=="0") return;
            started=true; CheckUpdates();
#endif
        }
        private void CheckUpdates()
        {
            if (checking) return; checking=true; check.Enabled=false; ApplyLanguage();
            ThreadPool.QueueUserWorkItem(delegate {
                var value=ReleaseChannel.Check();
                if (IsDisposed || !IsHandleCreated) return;
                try { BeginInvoke((Action)delegate { if (IsDisposed) return; result=value; checking=false; check.Enabled=true; ApplyLanguage(); }); }
                catch (InvalidOperationException) { }
            });
        }
    }
}
