using System.ComponentModel;
using System.Runtime.CompilerServices;

namespace EODCreationKit.State;

public interface IUiDispatcher
{
    void Post(Action action);
}

public sealed class InlineUiDispatcher : IUiDispatcher
{
    public static readonly InlineUiDispatcher Instance = new();

    public void Post(Action action) => action();
}

public abstract class ObservableBase : INotifyPropertyChanged
{
    public event PropertyChangedEventHandler? PropertyChanged;

    protected bool SetProperty<T>(ref T storage, T value, [CallerMemberName] string? propertyName = null)
    {
        if (EqualityComparer<T>.Default.Equals(storage, value))
        {
            return false;
        }
        storage = value;
        OnPropertyChanged(propertyName);
        return true;
    }

    protected void OnPropertyChanged([CallerMemberName] string? propertyName = null) =>
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(propertyName));
}
