using EODCreationKit.Bridge;
using EODCreationKit.State;

namespace EODCreationKit.Views;

[Flags]
public enum ViewportModifiers
{
    None = 0,
    Shift = 1 << 0,
    Control = 1 << 1,
    Alt = 1 << 2,
    Command = 1 << 3,
}

/// Focus-scoped Windows viewport input controller matching `InteractiveMetalView` (`ViewportInputHost.swift`) 1:1:
/// Scene View hotkeys (`Q/W/E/R/Shift+R/M/X/K/G/Alt+G/F/H/F4`), `RMB+WASD/Q/E` freecam flight,
/// Precision Touchpad / wheel orbit-pan-dolly-pinch, brush wheel sizing, and `F4` Drive VK forwarding.
/// ledger: WF2-VIEW-01
public sealed class ViewportInputController
{
    public const ushort VkBack = 0x08;
    public const ushort VkReturn = 0x0D;
    public const ushort VkShift = 0x10;
    public const ushort VkEscape = 0x1B;
    public const ushort VkSpace = 0x20;
    public const ushort VkLeft = 0x25;
    public const ushort VkUp = 0x26;
    public const ushort VkRight = 0x27;
    public const ushort VkDown = 0x28;
    public const ushort VkDelete = 0x2E;
    public const ushort VkA = 0x41;
    public const ushort VkC = 0x43;
    public const ushort VkD = 0x44;
    public const ushort VkE = 0x45;
    public const ushort VkF = 0x46;
    public const ushort VkG = 0x47;
    public const ushort VkH = 0x48;
    public const ushort VkK = 0x4B;
    public const ushort VkM = 0x4D;
    public const ushort VkQ = 0x51;
    public const ushort VkR = 0x52;
    public const ushort VkS = 0x53;
    public const ushort VkW = 0x57;
    public const ushort VkX = 0x58;
    public const ushort VkF4 = 0x73;

    public sealed class Callbacks
    {
        public Func<bool> IsDriveMode { get; set; } = static () => false;
        public Func<FreecamPose, float[]> OrbitPivot { get; set; } = static p => p.Pos;
        public Func<bool> IsTextInputFocused { get; set; } = static () => false;
        public Func<bool> IsModalDialogOpen { get; set; } = static () => false;
        public Action OnToggleF4 { get; set; } = static () => { };
        public Action<ViewportTool> OnSelectTool { get; set; } = static _ => { };
        public Action OnToggleGizmoSpace { get; set; } = static () => { };
        public Action OnToggleSnapping { get; set; } = static () => { };
        public Action<bool> OnDropToGround { get; set; } = static _ => { };
        public Action OnFocusSelected { get; set; } = static () => { };
        public Action<ViewportPointer.Step> OnPointer { get; set; } = static _ => { };
        public Action OnClearSelection { get; set; } = static () => { };
        public Action OnHideSelected { get; set; } = static () => { };
        public Action OnFinishDrawing { get; set; } = static () => { };
        public Func<float, bool, bool> OnBrushWheel { get; set; } = static (_, _) => false;
        public Action OnDeleteSelected { get; set; } = static () => { };
        public Action<FreecamPose> OnCameraPoseChanged { get; set; } = static _ => { };
        public Action<bool, IReadOnlyList<byte>> OnDriveKeysChanged { get; set; } = static (_, _) => { };
        public Action<bool> OnFocusChanged { get; set; } = static _ => { };
    }

    private enum LeftButtonState { Up, Pressed, Dragging, Cancelled }

    private bool _rightMouseHeld;
    private bool _rightMouseLooked;
    private LeftButtonState _leftButton = LeftButtonState.Up;
    private (float X, float Y) _pressedAt;
    private double? _cameraMovedAt;
    private float[] _pivot = [0f, 0f, 0f];
    private double _pivotUsedAt = double.NegativeInfinity;
    private readonly HashSet<ushort> _heldVks = [];
    private bool _heldShift;
    private double _lastDriveKeepalive;
    private (float X, float Y)? _lastCursorPx;

    public Callbacks Handlers { get; } = new();
    public FreecamPose CameraPose = new();
    public (float X, float Y) PictureScale { get; set; } = (1f, 1f);
    public float BoundsWidth { get; set; } = 1280f;
    public float BoundsHeight { get; set; } = 720f;
    public bool IsFocused { get; private set; }

    private static double NowSeconds() => Environment.TickCount64 / 1000.0;

    public (float U, float V) PicturePoint(float px, float py)
    {
        float x = (px / MathF.Max(1f, BoundsWidth)) * 2f - 1f;
        float y = (py / MathF.Max(1f, BoundsHeight)) * 2f - 1f;
        return ((x / PictureScale.X + 1f) * 0.5f, (y / PictureScale.Y + 1f) * 0.5f);
    }

    public (float U, float V)? CurrentCursorOnPicture()
    {
        if (_lastCursorPx is not { } px) return null;
        var p = PicturePoint(px.X, px.Y);
        return IsInside(p) ? p : null;
    }

    public static bool IsInside((float U, float V) p) =>
        p.U is >= 0f and <= 1f && p.V is >= 0f and <= 1f;

    public void FocusGained()
    {
        IsFocused = true;
        _heldVks.Clear();
        Handlers.OnFocusChanged(true);
    }

    public void FocusLost()
    {
        IsFocused = false;
        _heldVks.Clear();
        _rightMouseHeld = false;
        CancelDrag();
        Handlers.OnDriveKeysChanged(false, []);
        Handlers.OnFocusChanged(false);
    }

    public void MouseMoved(float x, float y)
    {
        _lastCursorPx = (x, y);
        if (Handlers.IsDriveMode() || _leftButton != LeftButtonState.Up || _rightMouseHeld) return;
        var p = PicturePoint(x, y);
        Handlers.OnPointer(IsInside(p) ? new ViewportPointer.Step.Hover(p.U, p.V) : new ViewportPointer.Step.Leave());
    }

    public void MouseExited()
    {
        _lastCursorPx = null;
        if (!Handlers.IsDriveMode() && _leftButton == LeftButtonState.Up)
        {
            Handlers.OnPointer(new ViewportPointer.Step.Leave());
        }
    }

    public void LeftMouseDown(float x, float y)
    {
        _lastCursorPx = (x, y);
        if (!IsFocused) FocusGained();
        var p = PicturePoint(x, y);
        if (Handlers.IsDriveMode() || !IsInside(p)) return;
        _leftButton = LeftButtonState.Pressed;
        _pressedAt = (x, y);
        Handlers.OnPointer(new ViewportPointer.Step.Press(p.U, p.V));
    }

    public void LeftMouseDragged(float x, float y, ViewportModifiers mods = ViewportModifiers.None)
    {
        _lastCursorPx = (x, y);
        if (_leftButton is not (LeftButtonState.Pressed or LeftButtonState.Dragging)) return;
        if (_leftButton == LeftButtonState.Pressed)
        {
            float dx = x - _pressedAt.X;
            float dy = y - _pressedAt.Y;
            if (MathF.Sqrt(dx * dx + dy * dy) < 3f) return;
        }
        _leftButton = LeftButtonState.Dragging;
        var p = PicturePoint(x, y);
        Handlers.OnPointer(new ViewportPointer.Step.Drag(
            p.U,
            p.V,
            Ground: mods.HasFlag(ViewportModifiers.Control),
            Align: mods.HasFlag(ViewportModifiers.Alt)));
    }

    public void LeftMouseUp(float x, float y, ViewportModifiers mods = ViewportModifiers.None)
    {
        _lastCursorPx = (x, y);
        var state = _leftButton;
        _leftButton = LeftButtonState.Up;
        if (state == LeftButtonState.Pressed)
        {
            var p = PicturePoint(_pressedAt.X, _pressedAt.Y);
            Handlers.OnPointer(new ViewportPointer.Step.Click(p.U, p.V, Alt: mods.HasFlag(ViewportModifiers.Alt)));
        }
        else if (state == LeftButtonState.Dragging)
        {
            Handlers.OnPointer(new ViewportPointer.Step.EndDrag(Cancel: false));
        }
    }

    public void MiddleMouseDragged(float deltaX, float deltaY)
    {
        if (Handlers.IsDriveMode()) return;
        float perPoint = 2f * DepthOf(Handlers.OrbitPivot(CameraPose)) *
                         MathF.Tan(CameraPose.FovDeg * MathF.PI / 360f) / MathF.Max(240f, BoundsHeight);
        CameraPose.ApplyPan(-deltaX * perPoint, deltaY * perPoint);
        CameraMoved();
    }

    public void RightMouseDown()
    {
        if (!IsFocused) FocusGained();
        _rightMouseHeld = true;
        _rightMouseLooked = false;
    }

    public void RightMouseDragged(float deltaX, float deltaY)
    {
        if (!_rightMouseHeld || Handlers.IsDriveMode()) return;
        if (deltaX == 0f && deltaY == 0f) return;
        _rightMouseLooked = true;
        CameraPose.ApplyLook(deltaX * 0.0045f, -deltaY * 0.0045f);
        CameraMoved();
    }

    public void RightMouseUp()
    {
        if (_rightMouseHeld && !_rightMouseLooked && !Handlers.IsDriveMode())
        {
            Handlers.OnFinishDrawing();
        }
        _rightMouseHeld = false;
    }

    public void ScrollWheel(
        float dx,
        float dy,
        ViewportModifiers mods = ViewportModifiers.None,
        bool precise = true,
        bool began = false,
        bool inertia = false,
        double? timestampSec = null)
    {
        if (Handlers.IsDriveMode()) return;
        if (_rightMouseHeld)
        {
            float step = dy > 0f ? 1.1f : (dy < 0f ? 1f / 1.1f : 1f);
            CameraPose.MoveSpeed = Math.Clamp(CameraPose.MoveSpeed * step, 1f, 400f);
            return;
        }
        if (inertia) return;

        if (!precise && (mods & (ViewportModifiers.Shift | ViewportModifiers.Control)) != 0)
        {
            float turn = Math.Clamp(dy + dx, -3f, 3f);
            if (Handlers.OnBrushWheel(turn, mods.HasFlag(ViewportModifiers.Control))) return;
        }

        if (dx == 0f && dy == 0f) return;
        float[] pivot = GesturePivot(began, timestampSec ?? NowSeconds());
        float pivotDist = DepthOf(pivot);
        float viewW = MathF.Max(320f, BoundsWidth);
        float viewH = MathF.Max(240f, BoundsHeight);

        if (precise)
        {
            if (mods.HasFlag(ViewportModifiers.Alt))
            {
                CameraPose.ApplyOrbit(pivot, (dx / viewW) * MathF.PI * 1.5f, (dy / viewH) * MathF.PI * 1.15f);
            }
            else if (mods.HasFlag(ViewportModifiers.Shift))
            {
                float worldPerPx = (2f * pivotDist * MathF.Tan(CameraPose.FovDeg * MathF.PI / 360f)) / viewH;
                CameraPose.ApplyPan(-dx * worldPerPx, dy * worldPerPx);
            }
            else
            {
                CameraPose.ApplyDolly(dy * (pivotDist / viewH) * 2.2f);
            }
        }
        else
        {
            if (mods.HasFlag(ViewportModifiers.Alt))
            {
                CameraPose.ApplyOrbit(pivot, dx * 0.04f, dy * 0.04f);
            }
            else if (mods.HasFlag(ViewportModifiers.Shift))
            {
                CameraPose.ApplyPan(-dx * pivotDist * 0.03f, dy * pivotDist * 0.03f);
            }
            else
            {
                CameraPose.ApplyDolly(dy * pivotDist * 0.12f);
            }
        }
        CameraMoved();
    }

    public void PinchMagnify(float magnification, bool began = false, double? timestampSec = null)
    {
        if (Handlers.IsDriveMode() || magnification == 0f) return;
        float pivotDist = DepthOf(GesturePivot(began, timestampSec ?? NowSeconds()));
        CameraPose.ApplyDolly(magnification * pivotDist * 1.15f);
        CameraMoved();
    }

    public bool TakesKeyFromElsewhere(ushort vk, ViewportModifiers mods = ViewportModifiers.None)
    {
        if (IsFocused || Handlers.IsModalDialogOpen() || Handlers.IsTextInputFocused() ||
            Handlers.IsDriveMode() || (mods & (ViewportModifiers.Control | ViewportModifiers.Command)) != 0)
        {
            return false;
        }
        bool allowed = vk is VkBack or VkDelete or VkEscape or
                       VkQ or VkW or VkE or VkR or VkM or VkX or VkK or VkG or VkF or VkH;
        if (!allowed) return false;
        KeyDown(vk, mods, isRepeat: false);
        _heldVks.Clear();
        return true;
    }

    public bool KeyDown(ushort vk, ViewportModifiers mods = ViewportModifiers.None, bool isRepeat = false)
    {
        _heldShift = mods.HasFlag(ViewportModifiers.Shift) || vk == VkShift;
        if (Handlers.IsTextInputFocused() || mods.HasFlag(ViewportModifiers.Control) || mods.HasFlag(ViewportModifiers.Command))
        {
            return false;
        }
        if (vk == VkF4)
        {
            _heldVks.Clear();
            Handlers.OnToggleF4();
            return true;
        }
        if (vk == VkEscape && !Handlers.IsDriveMode())
        {
            if (_leftButton == LeftButtonState.Dragging) CancelDrag();
            else Handlers.OnClearSelection();
            return true;
        }
        if ((vk == VkBack || vk == VkDelete) && !Handlers.IsDriveMode() && !_rightMouseHeld)
        {
            if (!isRepeat && _leftButton == LeftButtonState.Up) Handlers.OnDeleteSelected();
            return true;
        }
        if (vk == VkReturn && !Handlers.IsDriveMode())
        {
            Handlers.OnFinishDrawing();
            return true;
        }

        _heldVks.Add(vk);
        if (Handlers.IsDriveMode())
        {
            EmitDriveKeys(focused: true);
            return true;
        }
        if (_rightMouseHeld || isRepeat) return true;

        switch (vk)
        {
            case VkQ: Handlers.OnSelectTool(ViewportTool.Select); break;
            case VkW: Handlers.OnSelectTool(ViewportTool.Move); break;
            case VkE: Handlers.OnSelectTool(ViewportTool.Rotate); break;
            case VkR: Handlers.OnSelectTool(mods.HasFlag(ViewportModifiers.Shift) ? ViewportTool.Skew : ViewportTool.Scale); break;
            case VkM: Handlers.OnSelectTool(ViewportTool.Ruler); break;
            case VkX: Handlers.OnToggleGizmoSpace(); break;
            case VkK: Handlers.OnToggleSnapping(); break;
            case VkG: Handlers.OnDropToGround(mods.HasFlag(ViewportModifiers.Alt)); break;
            case VkF: Handlers.OnFocusSelected(); break;
            case VkH: Handlers.OnHideSelected(); break;
        }
        return true;
    }

    public void KeyUp(ushort vk, ViewportModifiers mods = ViewportModifiers.None)
    {
        _heldVks.Remove(vk);
        _heldShift = mods.HasFlag(ViewportModifiers.Shift);
        if (Handlers.IsDriveMode())
        {
            EmitDriveKeys(focused: true);
        }
    }

    public void StepTick(float dt)
    {
        double now = NowSeconds();
        if (Handlers.IsDriveMode())
        {
            if (_heldVks.Count > 0 || (now - _lastDriveKeepalive) >= 0.15)
            {
                _lastDriveKeepalive = now;
                EmitDriveKeys(focused: IsFocused);
            }
            return;
        }

        if (_cameraMovedAt.HasValue && (now - _cameraMovedAt.Value) > 0.15)
        {
            _cameraMovedAt = null;
            if (_lastCursorPx is { } px) MouseMoved(px.X, px.Y);
            Handlers.OnPointer(new ViewportPointer.Step.LookAhead());
        }

        if (!_rightMouseHeld || _heldVks.Count == 0) return;
        float fwd = 0f, right = 0f, up = 0f;
        if (_heldVks.Contains(VkW)) fwd += 1f;
        if (_heldVks.Contains(VkS)) fwd -= 1f;
        if (_heldVks.Contains(VkD)) right += 1f;
        if (_heldVks.Contains(VkA)) right -= 1f;
        if (_heldVks.Contains(VkE)) up += 1f;
        if (_heldVks.Contains(VkQ)) up -= 1f;

        if (fwd != 0f || right != 0f || up != 0f)
        {
            _rightMouseLooked = true;
            CameraPose.ApplyFly(fwd, right, up, dt, boost: _heldShift);
            CameraMoved();
        }
    }

    private void CameraMoved()
    {
        if (!_cameraMovedAt.HasValue) Handlers.OnPointer(new ViewportPointer.Step.Leave());
        _cameraMovedAt = NowSeconds();
        Handlers.OnCameraPoseChanged(CameraPose);
    }

    private void CancelDrag()
    {
        if (_leftButton == LeftButtonState.Dragging)
        {
            Handlers.OnPointer(new ViewportPointer.Step.EndDrag(Cancel: true));
        }
        if (_leftButton != LeftButtonState.Up) _leftButton = LeftButtonState.Cancelled;
    }

    private float[] GesturePivot(bool began, double timestampSec)
    {
        if (began || (timestampSec - _pivotUsedAt) > 0.4)
        {
            _pivot = Handlers.OrbitPivot(CameraPose);
        }
        _pivotUsedAt = timestampSec;
        return _pivot;
    }

    private float DepthOf(IReadOnlyList<float> p)
    {
        var (_, _, f) = CameraPose.Basis();
        var at = CameraPose.Pos;
        return MathF.Max(4f, (p[0] - at[0]) * f.X + (p[1] - at[1]) * f.Y + (p[2] - at[2]) * f.Z);
    }

    private void EmitDriveKeys(bool focused)
    {
        var vks = new List<byte>(_heldVks.Count + 1);
        foreach (ushort vk in _heldVks)
        {
            if (vk <= 0xFF) vks.Add((byte)vk);
        }
        if (_heldShift && !vks.Contains((byte)VkShift)) vks.Add((byte)VkShift);
        Handlers.OnDriveKeysChanged(focused, vks);
    }
}
