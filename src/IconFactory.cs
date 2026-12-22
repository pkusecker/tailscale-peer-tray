using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.IO;
using System.Runtime.InteropServices;

namespace TailscalePeerTray
{
    public static class IconFactory
    {
        [DllImport("user32.dll", CharSet = CharSet.Auto)]
        private static extern bool DestroyIcon(IntPtr hIcon);

        private static readonly Color DirectLight = Color.FromArgb(0x22, 0xC5, 0x5E);
        private static readonly Color DirectDark = Color.FromArgb(0x15, 0x80, 0x3D);
        private static readonly Color RelayLight = Color.FromArgb(0xF5, 0x9E, 0x0B);
        private static readonly Color RelayDark = Color.FromArgb(0xB4, 0x53, 0x09);
        private static readonly Color BlueLight = Color.FromArgb(0x3B, 0x82, 0xF6);
        private static readonly Color BlueDark = Color.FromArgb(0x1D, 0x4E, 0xD8);
        private static readonly Color InactiveLight = Color.FromArgb(0x64, 0x74, 0x8B);
        private static readonly Color InactiveDark = Color.FromArgb(0x33, 0x41, 0x55);
        private static readonly Color ErrorLight = Color.FromArgb(0xEF, 0x44, 0x44);
        private static readonly Color ErrorDark = Color.FromArgb(0xB9, 0x1C, 0x1C);

        public static Dictionary<TrayState, Icon> CreateStateIcons(Size iconSize)
        {
            Dictionary<TrayState, Icon> icons = new Dictionary<TrayState, Icon>();
            foreach (TrayState state in Enum.GetValues(typeof(TrayState)))
            {
                using (Bitmap bitmap = RenderStateBitmap(state, iconSize.Width))
                {
                    icons[state] = CreateIconFromBitmap(bitmap, iconSize);
                }
            }
            return icons;
        }

        public static Bitmap RenderStateBitmap(TrayState state, int size)
        {
            Bitmap bitmap = new Bitmap(size, size, PixelFormat.Format32bppArgb);
            using (Graphics g = Graphics.FromImage(bitmap))
            {
                ConfigureHighQuality(g);
                g.Clear(Color.Transparent);
                DrawState(g, size, state);
            }
            return bitmap;
        }

        public static Bitmap CreateDotBitmap(PeerKind kind)
        {
            Bitmap bitmap = new Bitmap(16, 16, PixelFormat.Format32bppArgb);
            Color color;
            switch (kind)
            {
                case PeerKind.Direct:
                    color = Color.FromArgb(0x16, 0xA3, 0x4A);
                    break;
                case PeerKind.RelayDerp:
                case PeerKind.RelayPeer:
                    color = Color.FromArgb(0xD9, 0x77, 0x06);
                    break;
                case PeerKind.Pending:
                    color = Color.FromArgb(0x25, 0x63, 0xEB);
                    break;
                default:
                    color = Color.FromArgb(0x94, 0xA3, 0xB8);
                    break;
            }
            using (Graphics g = Graphics.FromImage(bitmap))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                g.Clear(Color.Transparent);
                using (SolidBrush brush = new SolidBrush(color))
                {
                    g.FillEllipse(brush, 3.5f, 3.5f, 9f, 9f);
                }
            }
            return bitmap;
        }

        public static void WriteAppIcon(string icoPath)
        {
            int[] sizes = new int[] { 16, 32, 48, 256 };
            List<byte[]> frames = new List<byte[]>();
            foreach (int size in sizes)
            {
                using (Bitmap bitmap = RenderStateBitmap(TrayState.NoOnlinePeers, size))
                {
                    if (size >= 256)
                    {
                        using (MemoryStream stream = new MemoryStream())
                        {
                            bitmap.Save(stream, ImageFormat.Png);
                            frames.Add(stream.ToArray());
                        }
                    }
                    else
                    {
                        frames.Add(EncodeDibFrame(bitmap));
                    }
                }
            }

            using (FileStream fs = File.Create(icoPath))
            using (BinaryWriter writer = new BinaryWriter(fs))
            {
                writer.Write((ushort)0);
                writer.Write((ushort)1);
                writer.Write((ushort)frames.Count);
                int offset = 6 + 16 * frames.Count;
                for (int i = 0; i < frames.Count; i++)
                {
                    int size = sizes[i];
                    writer.Write((byte)(size >= 256 ? 0 : size));
                    writer.Write((byte)(size >= 256 ? 0 : size));
                    writer.Write((byte)0);
                    writer.Write((byte)0);
                    writer.Write((ushort)1);
                    writer.Write((ushort)32);
                    writer.Write((uint)frames[i].Length);
                    writer.Write((uint)offset);
                    offset += frames[i].Length;
                }
                foreach (byte[] frame in frames)
                    writer.Write(frame);
            }
        }

        private static byte[] EncodeDibFrame(Bitmap bitmap)
        {
            int width = bitmap.Width;
            int height = bitmap.Height;
            int xorSize = width * height * 4;
            int maskStride = ((width + 31) / 32) * 4;
            int maskSize = maskStride * height;

            using (MemoryStream stream = new MemoryStream())
            using (BinaryWriter writer = new BinaryWriter(stream))
            {
                writer.Write((uint)40);
                writer.Write(width);
                writer.Write(height * 2);
                writer.Write((ushort)1);
                writer.Write((ushort)32);
                writer.Write((uint)0);
                writer.Write((uint)(xorSize + maskSize));
                writer.Write(0);
                writer.Write(0);
                writer.Write((uint)0);
                writer.Write((uint)0);

                byte[] mask = new byte[maskSize];
                for (int y = height - 1; y >= 0; y--)
                {
                    int maskRow = (height - 1 - y) * maskStride;
                    for (int x = 0; x < width; x++)
                    {
                        Color c = bitmap.GetPixel(x, y);
                        writer.Write(c.B);
                        writer.Write(c.G);
                        writer.Write(c.R);
                        writer.Write(c.A);
                        if (c.A == 0)
                            mask[maskRow + (x / 8)] |= (byte)(0x80 >> (x % 8));
                    }
                }
                writer.Write(mask);
                writer.Flush();
                return stream.ToArray();
            }
        }

        private static Icon CreateIconFromBitmap(Bitmap bitmap, Size iconSize)
        {
            IntPtr handle = bitmap.GetHicon();
            try
            {
                using (Icon temp = Icon.FromHandle(handle))
                {
                    return new Icon(temp, iconSize);
                }
            }
            finally
            {
                DestroyIcon(handle);
            }
        }

        private static void ConfigureHighQuality(Graphics g)
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.InterpolationMode = InterpolationMode.HighQualityBicubic;
            g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
        }

        private static void DrawState(Graphics g, float size, TrayState state)
        {
            RectangleF bounds = new RectangleF(0.5f, 0.5f, size - 1f, size - 1f);
            float radius = Math.Max(2.2f, size * 0.22f);
            using (GraphicsPath path = CreateRoundedRect(bounds, radius))
            {
                switch (state)
                {
                    case TrayState.Direct:
                        FillGradient(g, path, size, DirectLight, DirectDark);
                        DrawCenteredGlyph(g, "P", size * 0.68f, size * 0.5f, size * 0.5f, size, -size * 0.015f);
                        break;
                    case TrayState.Relay:
                        FillGradient(g, path, size, RelayLight, RelayDark);
                        DrawCenteredGlyph(g, "R", size * 0.68f, size * 0.5f, size * 0.5f, size, -size * 0.015f);
                        break;
                    case TrayState.Mixed:
                        DrawMixedBackground(g, path, size);
                        float mixedFont = size * 0.44f;
                        DrawCenteredGlyph(g, "P", mixedFont, size * 0.26f, size * 0.5f, size, -size * 0.015f);
                        DrawCenteredGlyph(g, "R", mixedFont, size * 0.74f, size * 0.5f, size, -size * 0.015f);
                        break;
                    case TrayState.NoOnlinePeers:
                        FillGradient(g, path, size, BlueLight, BlueDark);
                        float tsFont = size * 0.43f;
                        DrawCenteredGlyph(g, "T", tsFont, size * 0.35f, size * 0.5f, size, -size * 0.015f);
                        DrawCenteredGlyph(g, "S", tsFont, size * 0.65f, size * 0.5f, size, -size * 0.015f);
                        break;
                    case TrayState.Pending:
                        FillGradient(g, path, size, BlueLight, BlueDark);
                        DrawCenteredGlyph(g, "…", size * 0.64f, size * 0.5f, size * 0.5f, size, -size * 0.16f);
                        break;
                    case TrayState.Inactive:
                        FillGradient(g, path, size, InactiveLight, InactiveDark);
                        DrawCenteredGlyph(g, "–", size * 0.68f, size * 0.5f, size * 0.5f, size, 0f);
                        break;
                    default:
                        FillGradient(g, path, size, ErrorLight, ErrorDark);
                        DrawCenteredGlyph(g, "!", size * 0.70f, size * 0.5f, size * 0.5f, size, -size * 0.01f);
                        break;
                }
            }
        }

        private static void DrawMixedBackground(Graphics g, GraphicsPath path, float size)
        {
            GraphicsState saved = g.Save();
            g.SetClip(path, CombineMode.Intersect);

            float half = size * 0.5f;
            using (LinearGradientBrush left = new LinearGradientBrush(
                new PointF(0f, 0f), new PointF(half, size), DirectLight, DirectDark))
            {
                g.FillRectangle(left, 0f, 0f, half + 0.6f, size);
            }
            using (LinearGradientBrush right = new LinearGradientBrush(
                new PointF(half, 0f), new PointF(size, size), RelayLight, RelayDark))
            {
                g.FillRectangle(right, half - 0.3f, 0f, half + 0.3f, size);
            }
            g.Restore(saved);

            using (Pen divider = new Pen(Color.FromArgb(95, 255, 255, 255), Math.Max(0.75f, size * 0.028f)))
            {
                float inset = radiusInset(size);
                g.DrawLine(divider, half, inset, half, size - inset);
            }
        }

        private static float radiusInset(float size)
        {
            return 0.5f + Math.Max(2.2f, size * 0.22f) * 0.75f;
        }

        private static void FillGradient(Graphics g, GraphicsPath path, float size, Color light, Color dark)
        {
            using (LinearGradientBrush brush = new LinearGradientBrush(
                new PointF(0f, 0f), new PointF(size, size), light, dark))
            {
                g.FillPath(brush, path);
            }
        }

        private static void DrawCenteredGlyph(Graphics g, string text, float fontSizePx, float centerX, float centerY, float size, float yOffset)
        {
            using (Font font = new Font("Segoe UI", fontSizePx, FontStyle.Bold, GraphicsUnit.Pixel))
            using (StringFormat format = new StringFormat(StringFormat.GenericTypographic))
            using (SolidBrush brush = new SolidBrush(Color.White))
            {
                format.Alignment = StringAlignment.Center;
                format.LineAlignment = StringAlignment.Center;
                format.FormatFlags = StringFormatFlags.NoClip | StringFormatFlags.NoWrap;
                RectangleF layout = new RectangleF(centerX - size, centerY - size + yOffset, size * 2f, size * 2f);
                g.DrawString(text, font, brush, layout, format);
            }
        }

        private static GraphicsPath CreateRoundedRect(RectangleF rect, float radius)
        {
            float diameter = radius * 2f;
            GraphicsPath path = new GraphicsPath();
            path.AddArc(rect.X, rect.Y, diameter, diameter, 180f, 90f);
            path.AddArc(rect.Right - diameter, rect.Y, diameter, diameter, 270f, 90f);
            path.AddArc(rect.Right - diameter, rect.Bottom - diameter, diameter, diameter, 0f, 90f);
            path.AddArc(rect.X, rect.Bottom - diameter, diameter, diameter, 90f, 90f);
            path.CloseFigure();
            return path;
        }
    }
}
