using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.IO;
using System.Text;
using TailscalePeerTray;

internal static class IconPreview
{
    private static readonly TrayState[] States = new TrayState[]
    {
        TrayState.Direct,
        TrayState.Relay,
        TrayState.Mixed,
        TrayState.NoOnlinePeers,
        TrayState.Pending,
        TrayState.Inactive,
        TrayState.Error
    };

    private static readonly string[] Labels = new string[]
    {
        "直连 P2P",
        "中转 DERP",
        "混合 P2P+R",
        "无在线设备",
        "等待连接",
        "未运行",
        "状态错误"
    };

    private static int Main(string[] args)
    {
        try { Console.OutputEncoding = Encoding.UTF8; } catch { }
        string outputDir = args.Length > 0 ? args[0] : "docs";
        string icoPath = args.Length > 1 ? args[1] : Path.Combine("assets", "app.ico");
        Directory.CreateDirectory(outputDir);
        string icoDir = Path.GetDirectoryName(Path.GetFullPath(icoPath));
        if (!string.IsNullOrEmpty(icoDir))
            Directory.CreateDirectory(icoDir);

        RenderSheet(Path.Combine(outputDir, "icon-preview-dark.png"), Color.FromArgb(31, 31, 31), Color.FromArgb(229, 231, 235), Color.FromArgb(156, 163, 175));
        RenderSheet(Path.Combine(outputDir, "icon-preview-light.png"), Color.FromArgb(243, 244, 246), Color.FromArgb(17, 24, 39), Color.FromArgb(75, 85, 99));

        using (Bitmap appIcon = IconFactory.RenderStateBitmap(TrayState.NoOnlinePeers, 256))
        {
            appIcon.Save(Path.Combine(outputDir, "app-icon.png"), ImageFormat.Png);
        }
        IconFactory.WriteAppIcon(icoPath);
        Console.WriteLine("Wrote previews to " + outputDir + " and icon to " + icoPath);
        return 0;
    }

    private static void RenderSheet(string path, Color background, Color labelColor, Color subLabelColor)
    {
        int cellWidth = 150;
        int width = cellWidth * States.Length + 20;
        int height = 330;
        using (Bitmap sheet = new Bitmap(width, height, PixelFormat.Format32bppArgb))
        using (Graphics g = Graphics.FromImage(sheet))
        {
            g.Clear(background);
            g.SmoothingMode = SmoothingMode.None;
            g.InterpolationMode = InterpolationMode.NearestNeighbor;
            g.PixelOffsetMode = PixelOffsetMode.Half;
            g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;

            using (Font labelFont = new Font("Microsoft YaHei UI", 13f, FontStyle.Bold, GraphicsUnit.Pixel))
            using (Font subFont = new Font("Segoe UI", 10.5f, FontStyle.Regular, GraphicsUnit.Pixel))
            using (Font captionFont = new Font("Microsoft YaHei UI", 10.5f, FontStyle.Regular, GraphicsUnit.Pixel))
            using (SolidBrush labelBrush = new SolidBrush(labelColor))
            using (SolidBrush subBrush = new SolidBrush(subLabelColor))
            using (StringFormat center = new StringFormat())
            {
                center.Alignment = StringAlignment.Center;
                center.LineAlignment = StringAlignment.Center;

                for (int i = 0; i < States.Length; i++)
                {
                    TrayState state = States[i];
                    float centerX = 10 + cellWidth * i + cellWidth * 0.5f;

                    g.DrawString(Labels[i], labelFont, labelBrush, new RectangleF(centerX - 70, 10, 140, 20), center);
                    g.DrawString(state.ToString(), subFont, subBrush, new RectangleF(centerX - 70, 30, 140, 16), center);

                    using (Bitmap icon32 = IconFactory.RenderStateBitmap(state, 32))
                    {
                        Rectangle dest = new Rectangle((int)centerX - 32, 58, 64, 64);
                        g.DrawImage(icon32, dest);
                    }

                    using (Bitmap icon16 = IconFactory.RenderStateBitmap(state, 16))
                    {
                        Rectangle dest = new Rectangle((int)centerX - 64, 156, 128, 128);
                        g.DrawImage(icon16, dest);
                    }
                }

                g.DrawString("上排：32px 图标的 2 倍放大　下排：16px 托盘实际尺寸的 8 倍放大", captionFont, subBrush,
                    new RectangleF(10, height - 28, width - 20, 18), center);
            }
            sheet.Save(path, ImageFormat.Png);
        }
    }
}
