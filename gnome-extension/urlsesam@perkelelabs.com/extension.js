import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

export default class UrlSesamExtension extends Extension {
    constructor(metadata) {
        super(metadata);
        this._epoch = 0;
        this._impl = null;
    }

    enable() {
        const epoch = ++this._epoch;
        import(`./impl.js?v=${Date.now()}_${epoch}`)
            .then(mod => {
                if (this._epoch !== epoch)
                    return;
                this._impl = new mod.UrlSesamActivationHelper();
                this._impl.enable();
            })
            .catch(err => {
                console.error('urlsesam extension load error:', err);
            });
    }

    disable() {
        this._epoch++;
        if (this._impl) {
            this._impl.disable();
            this._impl = null;
        }
    }
}
