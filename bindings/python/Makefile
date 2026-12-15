# Increase the jobs to more to speed up the compilation time.
jobs=6

build-ext:
	python3 setup.py build_ext -i -j$(jobs)

build-ext-force:
	python3 setup.py build_ext -fi -j$(jobs)

# `-P` keeps the working directory off sys.path: the `build/` directory setuptools leaves here would otherwise
#  shadow the `build` package.
build-dist:
	python3 -P -m build --sdist

# Builds with the tools `make init` installed, like `setup.py install` did, instead of an isolated environment.
#  `make test` runs from this directory, where the source `libmata/` shadows the installed package, so the
#  extensions are also built in place.
install:
	python3 setup.py build_ext -fi
	pip3 install --no-build-isolation --force-reinstall .

test:
	python3 -m pytest --durations=5 --cov=./ --cov-report term-missing:skip-covered tests/

# The tests exercise to_dataframe() and to_networkx_graph(), hence the pandas and plotting extras.
init:
	# pip 25.1+ reads the development dependencies from the shared dependency group in pyproject.toml, so the
	#  versions are exactly the ones `uv sync` uses, not a second copy.
	pip3 install --upgrade "pip>=25.1"
	pip3 install --group pyproject.toml:dev "./[pandas,plotting]"

build-install: build-ext install

pypi-release: build-dist

clean:
	find . -type d \( -name "__pycache__" -o -name "*.egg-info" \) -exec rm -rf {} +
	find . -type f \( -name "*.cpp" -o -name "*.dot" -o -name "*.so" -o -name "*.pdf" \) -exec rm -f {} +
	rm -rf \
		.coverage \
		dist/ \
		MANIFEST \
		virtenv

.PHONY: build-ext build-dist install init test pypi-release clean
