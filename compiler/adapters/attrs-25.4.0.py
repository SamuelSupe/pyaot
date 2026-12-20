# SPDX-License-Identifier: MIT
# Static method factories for attrs 25.4.0. Inserted into attr._make before
# its own Attribute, Factory, and Converter classes are constructed.
def _make_cached_property_getattr(cached_properties, original_getattr, cls):
    def __getattr__(self, item):
        func = cached_properties.get(item)
        if func is not None:
            result = func(self)
            _OBJ_SETATTR(self, item, result)
            return result
        if original_getattr is not None:
            return original_getattr(self, item)
        parent = super(cls, self)
        try:
            return parent.__getattribute__(item)
        except AttributeError:
            if not hasattr(parent, "__getattr__"):
                raise
            return parent.__getattr__(item)
    return __getattr__


def _repr_for(attrs, ns):
    fields = [(a, repr if a.repr is True else a.repr)
              for a in attrs if a.repr is not False]

    def __repr__(self):
        try:
            active = _compat.repr_context.already_repring
        except AttributeError:
            active = _compat.repr_context.already_repring = set()
        if id(self) in active:
            return "..."
        active.add(id(self))
        try:
            cls = self.__class__
            name = cls.__qualname__.rsplit(">.", 1)[-1] if ns is None else f"{ns}.{cls.__name__}"
            parts = []
            for a, fmt in fields:
                value = getattr(self, a.name) if a.init else getattr(self, a.name, NOTHING)
                parts.append(f"{a.name}={fmt(value)}")
            return f"{name}({', '.join(parts)})"
        finally:
            active.remove(id(self))

    return __repr__


def _cmp_value(a, obj):
    value = getattr(obj, a.name)
    return a.eq_key(value) if a.eq_key else value


def _eq_for(attrs):
    fields = tuple(a for a in attrs if a.eq)

    def __eq__(self, other):
        if self.__class__ is not other.__class__:
            return NotImplemented
        result = True
        for a in fields:
            if not result:
                return result
            result = _cmp_value(a, self) == _cmp_value(a, other)
        return result

    return __eq__


def _hash_for(cls, attrs, cache=False):
    fields = tuple(a for a in attrs if a.hash is True or (a.hash is None and a.eq is True))
    type_hash = hash(_generate_unique_filename(cls, "hash"))

    def __hash__(self):
        if cache:
            saved = getattr(self, _HASH_CACHE_FIELD)
            if saved is not None:
                return saved
        value = hash((type_hash, *(_cmp_value(a, self) for a in fields)))
        if cache:
            value = _CacheHashWrapper(value)
            _OBJ_SETATTR(self, _HASH_CACHE_FIELD, value)
        return value

    return __hash__


def _add_eq(cls, attrs=None):
    cls.__eq__ = _eq_for(cls.__attrs_attrs__ if attrs is None else attrs)
    cls.__ne__ = __ne__
    return cls


def _add_repr(cls, ns=None, attrs=None):
    cls.__repr__ = _repr_for(cls.__attrs_attrs__ if attrs is None else attrs, ns)
    return cls


def _add_hash(cls, attrs):
    cls.__hash__ = _hash_for(cls, attrs)
    return cls


def _init_for(builder, name):
    parameter = inspect.Parameter
    pos = parameter.POSITIONAL_OR_KEYWORD
    kw = parameter.KEYWORD_ONLY
    positional = [parameter("self", pos)]
    keywords = []
    annotations = {"return": None}
    pre, pre_args = builder._has_pre_init, builder._pre_init_has_args
    post, cache = builder._has_post_init, builder._cache_hash
    frozen, exc = builder._frozen, builder._is_exc
    has_setter = builder._on_setattr is not None and builder._on_setattr is not setters.NO_OP
    if frozen and has_setter:
        raise ValueError("Frozen classes can't use on_setattr.")
    steps = []
    for a in builder._attrs:
        if not a.init and a.default is NOTHING:
            continue
        if frozen and a.on_setattr is not None:
            raise ValueError("Frozen classes can't use on_setattr.")
        factory = a.default if isinstance(a.default, Factory) else None
        converter = a.converter
        if converter is not None and not isinstance(converter, Converter):
            converter = Converter(converter)
        steps.append((a, factory, converter, frozen or has_setter or a.on_setattr is not None))
        if not a.init:
            continue
        annotation = converter._first_param_type if converter is not None else a.type
        if annotation is not None:
            annotations[a.alias] = annotation
        default = NOTHING if factory else (parameter.empty if a.default is NOTHING else a.default)
        destination = keywords if a.kw_only else positional
        destination.append(parameter(a.alias, kw if a.kw_only else pos,
            default=default, annotation=annotations.get(a.alias, parameter.empty)))
    signature = inspect.Signature(positional + keywords, return_annotation=None)

    def initialize(self, *args, **kwargs):
        bound = signature.bind(self, *args, **kwargs)
        bound.apply_defaults()
        values = bound.arguments
        if pre:
            if pre_args:
                self.__attrs_pre_init__(*(values[p.name] for p in positional[1:]),
                                        **{p.name: values[p.name] for p in keywords})
            else:
                self.__attrs_pre_init__()
        for a, factory, converter, direct in steps:
            value = values[a.alias] if a.init else a.default
            if factory is not None and (not a.init or value is NOTHING):
                value = factory.factory(self) if factory.takes_self else factory.factory()
            if converter is not None:
                value = converter.__call__(value, self, a)
            if direct:
                _OBJ_SETATTR(self, a.name, value)
            else:
                setattr(self, a.name, value)
        if _config._run_validators is True:
            for a, _, _, _ in steps:
                if a.validator is not None:
                    a.validator(self, a, getattr(self, a.name))
        if post:
            self.__attrs_post_init__()
        if cache:
            _OBJ_SETATTR(self, _HASH_CACHE_FIELD, None)
        if exc:
            BaseException.__init__(self, *(getattr(self, a.name) for a, _, _, _ in steps if a.init))

    initialize.__name__ = name
    initialize.__annotations__ = annotations
    initialize.__signature__ = signature
    return initialize
