PREFIX ?= $(HOME)/.local
BINDIR ?= $(PREFIX)/bin
APPSDIR ?= $(PREFIX)/share/applications
ICONSDIR ?= $(PREFIX)/share/icons/hicolor/scalable/apps

.PHONY: all build install uninstall clean

all: build

build:
	cargo build --release

install: build
	install -d "$(BINDIR)" "$(APPSDIR)" "$(ICONSDIR)"
	install -m 0755 target/release/open-connect-simple-ui "$(BINDIR)/open-connect-simple-ui"
	install -m 0644 assets/open-connect-simple-ui.svg "$(ICONSDIR)/open-connect-simple-ui.svg"
	printf '[Desktop Entry]\nType=Application\nVersion=1.0\nName=Open Connect Simple UI\nComment=Simple VPN connection helper\nExec=$(BINDIR)/open-connect-simple-ui\nIcon=open-connect-simple-ui\nTerminal=false\nCategories=Network;Utility;\nStartupNotify=true\nKeywords=vpn;openconnect;gpclient;\n' > "$(APPSDIR)/open-connect-simple-ui.desktop"
	@if command -v gtk-update-icon-cache >/dev/null 2>&1; then \
		gtk-update-icon-cache -f -t "$(PREFIX)/share/icons/hicolor" 2>/dev/null || true; \
	fi
	@if command -v update-desktop-database >/dev/null 2>&1; then \
		update-desktop-database "$(APPSDIR)" 2>/dev/null || true; \
	fi
	@echo "Installed Open Connect Simple UI."
	@echo "You can now launch it from your Applications menu."
	@echo "If it does not appear immediately, log out and back in."

uninstall:
	rm -f "$(BINDIR)/open-connect-simple-ui" \
		"$(APPSDIR)/open-connect-simple-ui.desktop" \
		"$(ICONSDIR)/open-connect-simple-ui.svg"
	@echo "Removed Open Connect Simple UI launcher files."

clean:
	cargo clean
