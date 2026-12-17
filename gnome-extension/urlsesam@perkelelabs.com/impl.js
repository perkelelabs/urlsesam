import Gio from 'gi://Gio';

const DBUS_PATH = '/io/github/perkelelabs/UrlSesam';
const IFACE_XML = `
<node>
  <interface name="io.github.perkelelabs.UrlSesam">
    <method name="RequestActivationToken">
      <arg type="s" direction="out" name="token"/>
    </method>
  </interface>
</node>
`;

export class UrlSesamActivationHelper {
    constructor() {
        this._dbus = null;
    }

    enable() {
        if (!this._dbus) {
            this._dbus = Gio.DBusExportedObject.wrapJSObject(IFACE_XML, this);
            this._dbus.export(Gio.DBus.session, DBUS_PATH);
        }
    }

    disable() {
        if (this._dbus) {
            this._dbus.unexport();
            this._dbus = null;
        }
    }

    RequestActivationToken() {
        try {
            const timestamp = typeof global.display?.get_current_time_roundtrip === 'function'
                ? global.display.get_current_time_roundtrip()
                : global.get_current_time();
            const launchContext = global.create_app_launch_context(timestamp, -1);
            let token = '';
            try {
                token = launchContext.get_startup_notify_id(null, []) || '';
            } catch (_nullErr) {
                const appInfo = Gio.DesktopAppInfo.new('io.github.perkelelabs.UrlSesam.desktop');
                if (appInfo)
                    token = launchContext.get_startup_notify_id(appInfo, []) || '';
            }
            return token;
        } catch (err) {
            console.warn('urlsesam RequestActivationToken failed:', err);
            return '';
        }
    }
}
